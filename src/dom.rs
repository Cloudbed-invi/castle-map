//! Small helpers over `web-sys`.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{AddEventListenerOptions, Document, Element, Event, EventTarget, HtmlElement, HtmlInputElement, Window};

pub fn window() -> Window {
    web_sys::window().expect("runs in a browser")
}

pub fn doc() -> Document {
    window().document().expect("runs in a page")
}

/// Element from `index.html`. Missing ids are a programming error.
pub fn id(id: &str) -> Element {
    doc().get_element_by_id(id).unwrap_or_else(|| panic!("#{id} is missing from index.html"))
}

pub fn input(name: &str) -> HtmlInputElement {
    id(name).unchecked_into()
}

pub fn all(selector: &str) -> Vec<Element> {
    let list = doc().query_selector_all(selector).expect("valid selector");
    js_sys::Array::from(&list).iter().map(|e| e.unchecked_into()).collect()
}

pub fn set(el: &Element, attrs: &[(&str, &str)]) {
    for (name, value) in attrs {
        let _ = el.set_attribute(name, value);
    }
}

pub fn html(tag: &str, attrs: &[(&str, &str)]) -> Element {
    let el = doc().create_element(tag).expect("valid tag");
    set(&el, attrs);
    el
}

pub fn svg(tag: &str, attrs: &[(&str, &str)]) -> Element {
    let el = doc().create_element_ns(Some("http://www.w3.org/2000/svg"), tag).expect("valid tag");
    set(&el, attrs);
    el
}

pub fn add(parent: &Element, child: &Element) {
    let _ = parent.append_child(child);
}

pub fn clear(el: &Element) {
    el.set_text_content(None);
}

pub fn show(el: &Element, visible: bool) {
    el.unchecked_ref::<HtmlElement>().set_hidden(!visible);
}

/// Listen for the life of the page.
pub fn on<E: JsCast + 'static>(target: &EventTarget, name: &str, mut f: impl FnMut(E) + 'static) {
    let f = Closure::<dyn FnMut(Event)>::new(move |e: Event| f(e.unchecked_into()));
    let options = AddEventListenerOptions::new();
    options.set_passive(false);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
        name,
        f.as_ref().unchecked_ref(),
        &options,
    );
    f.forget();
}

/// The event's target, or its nearest ancestor, matching `selector`.
pub fn closest(event: &Event, selector: &str) -> Option<Element> {
    event.target()?.dyn_into::<Element>().ok()?.closest(selector).ok()?
}

pub fn load(key: &str) -> Option<String> {
    window().local_storage().ok()??.get_item(key).ok()?
}

/// Returns false when the browser refuses (private mode, storage full).
pub fn store(key: &str, value: &str) -> bool {
    matches!(window().local_storage(), Ok(Some(s)) if s.set_item(key, value).is_ok())
}

/// Today in the user's own time zone, as `YYYY-MM-DD`.
pub fn today() -> String {
    let d = js_sys::Date::new_0();
    format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date())
}

/// `x` rounded to a power-of-ten `scale`. Integer formatting keeps Rust's much
/// larger float formatter out of the download.
pub fn fixed(x: f64, scale: i64) -> String {
    let n = (x * scale as f64).round() as i64;
    let sign = if n < 0 { "-" } else { "" };
    let (whole, part) = (n.abs() / scale, n.abs() % scale);
    if part == 0 {
        return format!("{sign}{whole}");
    }
    let width = scale.ilog10() as usize;
    format!("{sign}{whole}.{part:0width$}")
}

/// A coordinate with at most two decimals.
pub fn px(x: f64) -> String {
    fixed(x, 100)
}

pub fn number(text: &str) -> Option<f64> {
    Some(js_sys::parse_float(text)).filter(|n| n.is_finite())
}
