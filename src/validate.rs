//! Consistency checks for (possibly hand-edited) projects. Problems are reported, never fatal.

use std::collections::HashSet;

use crate::model::{PanelLayout, Project, slot_cell};

pub fn validate(p: &Project) -> Vec<String> {
    let mut out = Vec::new();
    let mut ids = HashSet::new();
    let mut dup = |kind: &str, id: &str, out: &mut Vec<String>| {
        if !ids.insert(id.to_string()) {
            out.push(format!("Duplicate id \"{id}\" ({kind})"));
        }
    };

    for f in &p.floors {
        dup("floor", &f.id, &mut out);
    }
    let floor_exists = |id: &str| p.floors.iter().any(|f| f.id == id);

    for panel in &p.panels {
        dup("panel", &panel.id, &mut out);
        if let Some(f) = &panel.floor
            && !floor_exists(f)
        {
            out.push(format!(
                "Panel \"{}\" is on unknown floor \"{f}\"",
                panel.id
            ));
        }
        let mut used = HashSet::new();
        for b in &panel.breakers {
            dup("breaker", &b.id, &mut out);
            if b.slots.is_empty() {
                out.push(format!("Breaker \"{}\" has no slots", b.id));
            }
            for &s in &b.slots {
                if s == 0 || s > panel.slots {
                    out.push(format!(
                        "Breaker \"{}\" uses slot {s}, but panel \"{}\" has {} slots",
                        b.id, panel.id, panel.slots
                    ));
                } else if !used.insert(s) {
                    out.push(format!(
                        "Slot {s} of panel \"{}\" is used by more than one breaker",
                        panel.id
                    ));
                }
            }
            // Multi-pole breakers must occupy one contiguous strip.
            if b.slots.len() > 1 {
                let cells: Vec<_> = b.slots.iter().map(|&s| slot_cell(panel, s)).collect();
                let ok = match panel.layout {
                    PanelLayout::TwoColumn => cells.iter().all(|c| c.1 == cells[0].1),
                    PanelLayout::Rows => cells.iter().all(|c| c.0 == cells[0].0),
                };
                if !ok {
                    out.push(format!(
                        "Breaker \"{}\" slots {:?} are not adjacent",
                        b.id, b.slots
                    ));
                }
            }
        }
    }

    for item in &p.items {
        dup("item", &item.id, &mut out);
        if item.kind.powered_by_switch() && item.breaker.is_some() {
            out.push(format!(
                "{} \"{}\" has a breaker, but it is powered through its switch (remove it)",
                item.kind.title(),
                item.id
            ));
        }
        if !item.controls.is_empty() && !item.kind.is_switch() {
            out.push(format!(
                "Item \"{}\" has `controls` but is not a switch",
                item.id
            ));
        }
        for c in &item.controls {
            match p.item(c) {
                None => out.push(format!(
                    "Switch \"{}\" controls unknown item \"{c}\"",
                    item.id
                )),
                Some(t) if t.kind.is_switch() => out.push(format!(
                    "Switch \"{}\" controls another switch \"{c}\"",
                    item.id
                )),
                _ => {}
            }
        }
        if !floor_exists(&item.floor) {
            out.push(format!(
                "Item \"{}\" is on unknown floor \"{}\"",
                item.id, item.floor
            ));
        }
        if let Some(b) = &item.breaker
            && p.breaker(b).is_none()
        {
            out.push(format!(
                "Item \"{}\" references unknown breaker \"{b}\"",
                item.id
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Project {
        serde_json::from_str(include_str!("../examples/demo-house.json")).unwrap()
    }

    #[test]
    fn demo_is_valid() {
        assert_eq!(validate(&demo()), Vec::<String>::new());
    }

    #[test]
    fn catches_problems() {
        let mut p = demo();
        p.items[0].breaker = Some("nope".into());
        p.items[1].floor = "attic".into();
        let first = p.panels[0].breakers[0].slots[0];
        p.panels[0].breakers[1].slots = vec![first];
        let dup_id = p.items[0].id.clone();
        p.items[2].id = dup_id;
        let errs = validate(&p);
        assert!(
            errs.iter().any(|e| e.contains("unknown breaker \"nope\"")),
            "{errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.contains("unknown floor \"attic\"")),
            "{errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.contains("more than one breaker")),
            "{errs:?}"
        );
        assert!(errs.iter().any(|e| e.contains("Duplicate id")), "{errs:?}");
        let sw = p
            .items
            .iter()
            .position(|i| i.kind == crate::model::ItemKind::Switch)
            .unwrap();
        p.items[sw].controls = vec!["ghost".into()];
        let errs = validate(&p);
        assert!(
            errs.iter()
                .any(|e| e.contains("controls unknown item \"ghost\"")),
            "{errs:?}"
        );
    }
}
