//! Outline symbols, drawn in screen pixels around (0, 0).

use dioxus::prelude::*;

use crate::model::ItemKind;

/// Symbol radius in screen pixels (also the hit radius).
pub const SYMBOL_R: f64 = 7.0;

pub fn item_symbol(kind: ItemKind) -> Element {
    match kind {
        ItemKind::Outlet => rsx! {
            circle { cx: 0, cy: 0, r: 6 }
            line { x1: -2, y1: -2.5, x2: -2, y2: 2.5 }
            line { x1: 2, y1: -2.5, x2: 2, y2: 2.5 }
        },
        ItemKind::Switch => rsx! {
            rect { x: -6, y: -6, width: 12, height: 12 }
            text { class: "sym-text", x: 0, y: 0.5, font_size: 9, "S" }
        },
        ItemKind::Light => rsx! {
            circle { cx: 0, cy: 0, r: 6 }
            line { x1: -4.2, y1: -4.2, x2: 4.2, y2: 4.2 }
            line { x1: -4.2, y1: 4.2, x2: 4.2, y2: -4.2 }
        },
        ItemKind::Junction => rsx! {
            rect { x: -5, y: -5, width: 10, height: 10 }
            text { class: "sym-text", x: 0, y: 0.5, font_size: 8, "J" }
        },
        // Secondary (3/4-way) switch: like a switch, dashed outline.
        ItemKind::SecondarySwitch => rsx! {
            rect { x: -6, y: -6, width: 12, height: 12, stroke_dasharray: "2 1.5" }
            text { class: "sym-text", x: 0, y: 0.5, font_size: 9, "S" }
        },
        // Decorative bulb: small circle with short rays (drawn in the subdued color).
        ItemKind::Bulb => rsx! {
            circle { cx: 0, cy: 0, r: 3.2 }
            path { d: "M 0 -5 L 0 -6.6 M 0 5 L 0 6.6 M -5 0 L -6.6 0 M 5 0 L 6.6 0 M -3.6 -3.6 L -4.7 -4.7 M 3.6 -3.6 L 4.7 -4.7 M -3.6 3.6 L -4.7 4.7 M 3.6 3.6 L 4.7 4.7" }
        },
        ItemKind::Other => rsx! {
            path { d: "M 0 -7 L 7 0 L 0 7 L -7 0 Z" }
        },
        ItemKind::Appliance => rsx! {
            rect { x: -6, y: -5, width: 12, height: 10 }
            line { x1: -6, y1: -2, x2: 6, y2: -2 }
        },
    }
}

pub fn panel_symbol() -> Element {
    rsx! {
        rect { x: -6, y: -9, width: 12, height: 18 }
        line { x1: 0, y1: -6, x2: 0, y2: 6 }
        line { x1: -3, y1: -3, x2: 3, y2: -3 }
        line { x1: -3, y1: 0, x2: 3, y2: 0 }
        line { x1: -3, y1: 3, x2: 3, y2: 3 }
    }
}

/// A small standalone icon for buttons and legends.
#[component]
pub fn KindIcon(kind: ItemKind) -> Element {
    rsx! {
        svg { class: "icon", view_box: "-9 -9 18 18", width: 18, height: 18,
            g { class: "sym", {item_symbol(kind)} }
        }
    }
}

#[component]
pub fn PanelIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "-10 -10 20 20", width: 18, height: 18,
            g { class: "sym", {panel_symbol()} }
        }
    }
}
