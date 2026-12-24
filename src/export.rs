//! Draws the finished map straight onto a canvas and turns it into a PNG.
//!
//! Drawing it ourselves, rather than photographing the page, means the image is
//! the same on every device and never includes handles or selection boxes.

use crate::dom::{doc, px, window};
use crate::grid::{self, SIZE, VIEW_BOX};
use crate::schedule;
use crate::state::MapState;
use js_sys::{Function, Object, Promise, Reflect};
use std::f64::consts::PI;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, CanvasRenderingContext2d as Ctx, HtmlCanvasElement};

const FONT: &str = "Inter, system-ui, sans-serif";
const PAD: f64 = 20.0;
const WIDTH: f64 = VIEW_BOX.2 + 2.0 * PAD;
/// Sharpness of the image. 3x stays below the canvas size limit on iPhones.
pub const PIXELS: f64 = 3.0;
/// Baseline shift that centres text vertically, as a share of the font size.
pub const MIDDLE: f64 = 0.27;

/// Shrinks long titles so they stay inside the 160-wide box.
pub fn title_size(text: &str, normal: f64) -> f64 {
    normal.min(148.0 / (text.chars().count().max(1) as f64 * 0.6)).max(4.0)
}

fn font(ctx: &Ctx, weight: u32, size: f64) {
    ctx.set_font(&format!("{weight} {}px {FONT}", px(size)));
}

fn rounded(ctx: &Ctx, x: f64, y: f64, w: f64, h: f64, r: f64) -> Result<(), JsValue> {
    ctx.begin_path();
    ctx.move_to(x + r, y);
    ctx.arc_to(x + w, y, x + w, y + h, r)?;
    ctx.arc_to(x + w, y + h, x, y + h, r)?;
    ctx.arc_to(x, y + h, x, y, r)?;
    ctx.arc_to(x, y, x + w, y, r)?;
    ctx.close_path();
    Ok(())
}

fn diamond(ctx: &Ctx, x: f64, y: f64, r: f64) {
    ctx.begin_path();
    ctx.move_to(x, y - r);
    ctx.line_to(x + r, y);
    ctx.line_to(x, y + r);
    ctx.line_to(x - r, y);
    ctx.close_path();
}

pub fn long_date(date: &str) -> String {
    let parts: Vec<i32> = date.split('-').filter_map(|p| p.parse().ok()).collect();
    let [y, m, d] = parts[..] else { return date.into() };
    let options = Object::new();
    for (key, value) in [("year", "numeric"), ("month", "long"), ("day", "numeric")] {
        let _ = Reflect::set(&options, &key.into(), &value.into());
    }
    let locale = window().navigator().language().unwrap_or_else(|| "en".into());
    js_sys::Date::new_with_year_month_day(y as u32, m - 1, d).to_locale_date_string(&locale, &options).into()
}

/// `2 January 2027, SvS battle`
pub fn battle_text(date: &str) -> String {
    match schedule::battle_on(date) {
        Some(battle) => format!("{}, {}", long_date(date), battle.name()),
        None => long_date(date),
    }
}

/// Shortens a player name and picks a font size that fits inside a cell.
pub fn fit_name(name: &str) -> (String, f64) {
    let length = name.chars().count();
    let short = if length > 12 { name.chars().take(11).chain(['…']).collect() } else { name.to_string() };
    (short, (30.0 / (length.clamp(1, 12) as f64 * 0.6)).min(9.0))
}

struct KeyItem<'a> {
    color: &'a str,
    text: String,
    x: f64,
    row: usize,
}

/// Place key entries left to right, wrapping at `width`. Returns the row count.
fn layout_key<'a>(ctx: &Ctx, state: &'a MapState, width: f64) -> Result<(Vec<KeyItem<'a>>, usize), JsValue> {
    font(ctx, 700, 14.4);
    let (mut x, mut row) = (0.0, 0);
    let mut items = Vec::new();
    for (color, text) in state.key_entries() {
        let w = 32.0 + ctx.measure_text(&text)?.width();
        if x > 0.0 && x + w > width {
            x = 0.0;
            row += 1;
        }
        items.push(KeyItem { color, text, x, row });
        x += w + 15.0;
    }
    let rows = if items.is_empty() { 0 } else { row + 1 };
    Ok((items, rows))
}

fn draw_map(ctx: &Ctx, state: &MapState) -> Result<(), JsValue> {
    ctx.set_line_join("round");
    ctx.set_line_cap("round");
    ctx.set_text_align("center");

    font(ctx, 500, 11.0);
    ctx.set_line_width(1.0);
    for (n, u, v) in grid::cells() {
        let (x, y) = grid::to_xy(u as f64, v as f64);
        let fill = state.drawing.cells.get(&n).map_or("#ffffff", String::as_str);
        let (ink, border) = grid::cell_ink(fill);
        diamond(ctx, x, y, SIZE);
        ctx.set_fill_style_str(fill);
        ctx.fill();
        ctx.set_stroke_style_str(border);
        ctx.stroke();
        ctx.set_fill_style_str(ink);
        if let Some(name) = state.drawing.names.get(&n) {
            font(ctx, 500, 9.0);
            ctx.fill_text(&n.to_string(), x, y - 3.0)?;
            let (short, size) = fit_name(name);
            font(ctx, 700, size);
            ctx.fill_text(&short, x, y + 7.0)?;
            font(ctx, 500, 11.0);
        } else {
            ctx.fill_text(&n.to_string(), x, y + 4.0)?;
        }
    }
    for (name, u, v) in grid::TURRETS {
        let (x, y) = grid::to_xy(u as f64, v as f64);
        diamond(ctx, x, y, SIZE);
        ctx.set_fill_style_str("#ffffff");
        ctx.fill();
        ctx.set_line_width(4.0);
        ctx.set_stroke_style_str("#0f172a");
        ctx.stroke();
        font(ctx, 500, 16.0);
        ctx.set_fill_style_str("#64748b");
        ctx.fill_text(name, x, y + 5.0)?;
    }

    diamond(ctx, grid::CENTER.0, grid::CENTER.1, 336.0);
    ctx.set_line_width(4.0);
    ctx.set_stroke_style_str("#94a3b8");
    ctx.stroke();

    let subtitle = state.shown_subtitle();
    let (title, subtitle) = (state.title.trim(), subtitle.as_str());
    if !title.is_empty() || !subtitle.is_empty() {
        rounded(ctx, -80.0, 287.0, 160.0, 50.0, 4.0)?;
        ctx.set_fill_style_str("#ffffff");
        ctx.fill();
        ctx.set_line_width(2.0);
        ctx.set_stroke_style_str("#cbd5e1");
        ctx.stroke();
        let (title_y, subtitle_y) = title_rows(title, subtitle);
        let size = title_size(title, 18.0);
        font(ctx, 700, size);
        ctx.set_fill_style_str("#0f172a");
        ctx.fill_text(title, 0.0, title_y + size * 0.36)?;
        let size = title_size(subtitle, 12.0);
        font(ctx, 500, size);
        ctx.set_fill_style_str("#64748b");
        ctx.fill_text(subtitle, 0.0, subtitle_y + size * 0.36)?;
    }

    ctx.set_line_width(6.0);
    ctx.set_stroke_style_str(&state.border_color);
    for line in &state.drawing.lines {
        ctx.begin_path();
        for p in line {
            let (x, y) = grid::to_xy(p.u, p.v);
            ctx.line_to(x, y);
        }
        ctx.stroke();
    }

    for label in state.side_labels().iter().chain(&state.drawing.labels) {
        ctx.save();
        ctx.translate(label.x, label.y)?;
        ctx.rotate(label.rotate * PI / 180.0)?;
        font(ctx, 700, label.size);
        ctx.set_stroke_style_str("#ffffff");
        ctx.stroke_text(&label.text, 0.0, label.size * MIDDLE)?;
        ctx.set_fill_style_str("#0f172a");
        ctx.fill_text(&label.text, 0.0, label.size * MIDDLE)?;
        ctx.restore();
    }
    Ok(())
}

/// Vertical centres of the title and subtitle inside the castle box.
pub fn title_rows(title: &str, subtitle: &str) -> (f64, f64) {
    match (title.is_empty(), subtitle.is_empty()) {
        (false, false) => (303.0, 323.0),
        _ => (312.0, 312.0),
    }
}

const ROSTER_ROW: f64 = 22.0;

/// Names with their cell and coordinates, down the page in three columns.
fn draw_roster(ctx: &Ctx, state: &MapState, top: f64) -> Result<(), JsValue> {
    ctx.set_text_align("left");
    font(ctx, 700, 17.6);
    ctx.set_fill_style_str("#0f172a");
    ctx.fill_text("Positions", PAD, top + 16.0)?;
    font(ctx, 700, 13.0);
    ctx.set_fill_style_str("#b91c1c");
    ctx.set_text_align("right");
    ctx.fill_text("MEMBERS ONLY, DO NOT SHARE", PAD + VIEW_BOX.2, top + 16.0)?;
    ctx.set_text_align("left");
    let rows = state.drawing.names.len().div_ceil(3);
    for (i, (n, name)) in state.drawing.names.iter().enumerate() {
        let Some((gx, gy)) = grid::game_coords(*n) else { continue };
        let (x, y) = (PAD + (i / rows) as f64 * 270.0, top + 42.0 + (i % rows) as f64 * ROSTER_ROW);
        font(ctx, 500, 12.0);
        ctx.set_fill_style_str("#475569");
        ctx.fill_text(&n.to_string(), x, y)?;
        ctx.fill_text(&format!("{gx}:{gy}"), x + 200.0, y)?;
        font(ctx, 700, 12.0);
        ctx.set_fill_style_str("#0f172a");
        ctx.fill_text_with_max_width(name, x + 30.0, y, 162.0)?;
    }
    Ok(())
}

fn draw(canvas: &HtmlCanvasElement, state: &MapState, pixels: f64) -> Result<(), JsValue> {
    let ctx: Ctx = canvas.get_context("2d")?.ok_or("no canvas")?.unchecked_into();

    let date = if state.date.is_empty() { String::new() } else { long_date(&state.date) };
    font(&ctx, 500, 17.6);
    let battle = schedule::battle_on(&state.date).map_or("", schedule::Battle::name);
    let date_width = if date.is_empty() { 0.0 } else { ctx.measure_text(&date)?.width().max(130.0) + 20.0 };
    let (key, rows) = layout_key(&ctx, state, VIEW_BOX.2 - 34.0 - date_width)?;
    let key_height = if rows > 0 {
        62.0 + rows as f64 * 36.0 - 12.0
    } else if !date.is_empty() {
        62.0
    } else {
        0.0
    };
    let roster_top = VIEW_BOX.3 + 2.0 * PAD + if key_height > 0.0 { key_height + PAD } else { 0.0 };
    let roster_rows = state.drawing.names.len().div_ceil(3) as f64;
    let height = roster_top + if roster_rows > 0.0 { 42.0 + roster_rows * ROSTER_ROW } else { 0.0 };

    // Changing the size clears the canvas, so it comes after measuring.
    canvas.set_width((WIDTH * pixels) as u32);
    canvas.set_height((height * pixels) as u32);
    ctx.scale(pixels, pixels)?;
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, WIDTH, height);

    ctx.save();
    ctx.begin_path();
    ctx.rect(PAD, PAD, VIEW_BOX.2, VIEW_BOX.3);
    ctx.clip();
    ctx.translate(PAD - VIEW_BOX.0, PAD - VIEW_BOX.1)?;
    draw_map(&ctx, state)?;
    ctx.restore();

    if key_height > 0.0 {
        let top = VIEW_BOX.3 + 2.0 * PAD;
        rounded(&ctx, PAD + 1.0, top, VIEW_BOX.2 - 2.0, key_height, 8.0)?;
        ctx.set_fill_style_str("#f8fafc");
        ctx.fill();
        ctx.set_line_width(2.0);
        ctx.set_stroke_style_str("#e2e8f0");
        ctx.stroke();

        let left = PAD + 17.0;
        if rows > 0 {
            ctx.set_text_align("left");
            font(&ctx, 700, 17.6);
            ctx.set_fill_style_str("#0f172a");
            ctx.fill_text("Map Key", left, top + 32.0)?;
        }
        font(&ctx, 700, 14.4);
        for item in key {
            let y = top + 46.0 + item.row as f64 * 36.0;
            rounded(&ctx, left + item.x, y, 24.0, 24.0, 4.0)?;
            ctx.set_fill_style_str(item.color);
            ctx.fill();
            ctx.set_line_width(1.0);
            ctx.set_stroke_style_str("#cccccc");
            ctx.stroke();
            ctx.set_fill_style_str("#334155");
            ctx.fill_text(&item.text, left + item.x + 32.0, y + 17.0)?;
        }
        if !date.is_empty() {
            ctx.set_text_align("right");
            font(&ctx, 500, 17.6);
            ctx.set_fill_style_str("#64748b");
            let middle = top + key_height / 2.0;
            ctx.fill_text(&date, PAD + VIEW_BOX.2 - 17.0, middle - 4.0)?;
            font(&ctx, 700, 14.4);
            ctx.set_fill_style_str("#334155");
            ctx.fill_text(battle, PAD + VIEW_BOX.2 - 17.0, middle + 17.0)?;
        }
    }
    if roster_rows > 0.0 {
        draw_roster(&ctx, state, roster_top)?;
    }
    Ok(())
}

pub async fn png(state: &MapState, pixels: f64) -> Result<Blob, JsValue> {
    // Fonts must be ready before drawing. Offline, the system font is used.
    for weight in [500, 700] {
        let _ = JsFuture::from(doc().fonts().load(&format!("{weight} 16px Inter"))).await;
    }
    let canvas: HtmlCanvasElement = doc().create_element("canvas")?.unchecked_into();
    draw(&canvas, state, pixels)?;
    let done = Promise::new(&mut |resolve: Function, _| {
        let _ = canvas.to_blob(&resolve);
    });
    JsFuture::from(done).await?.dyn_into::<Blob>().map_err(|_| "The browser could not create the image".into())
}
