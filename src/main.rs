mod components;
mod geometry;
mod ha;
mod io;
mod json_format;
mod model;
mod schema;
mod snap;
mod state;
mod ui;
mod units;
mod validate;

fn main() {
    install_panic_banner();
    dioxus::launch(ui::app::Root);
}

/// A Rust panic stops the app; show it on the page instead of failing silently.
fn install_panic_banner() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        if let (Ok(el), Some(body)) = (doc.create_element("div"), doc.body()) {
            el.set_class_name("toast error crash");
            el.set_text_content(Some(&format!(
                "The app crashed, please reload the page. Details: {info}"
            )));
            let _ = body.append_child(&el);
        }
    }));
}
