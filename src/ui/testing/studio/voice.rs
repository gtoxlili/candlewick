//! Check the Kit properties even without a platform client. With
//! GPUI_A11Y_ACTIVE=1 inspect the actual AccessKit updates too, including
//! the children of the single canvas that paints the entire watchlist.
use super::*;
use gpui_kit::Role;
use std::collections::HashSet;

fn tree(w: &Window) -> Option<serde_json::Value> {
    let requested = std::env::var("GPUI_A11Y_ACTIVE").as_deref() == Ok("1");
    if !requested && !w.is_a11y_active() {
        return None;
    }
    Some(capture::tree(w).expect("an active GPUI client should receive a tree after a frame"))
}

pub(super) fn amount(w: &Window, revealed: bool) {
    // The mixed fixture. Check the number without the currency as the
    // sidebar and search may display it separately.
    let total = "127,320.82";
    if revealed {
        let readout = w.find("brief-total");
        assert_eq!(readout.role(), Some(Role::Label));
        assert!(readout.value().unwrap().contains(total));
    } else {
        assert!(w.try_find("brief-total").is_none());
        if let Some(holdings) = w.try_find("row-portfolio") {
            assert_eq!(holdings.description(), Some(t!("watch.shielded")));
            assert_eq!(holdings.value(), None);
        }
        if let Some(shield) = w.try_find("quick-shield") {
            assert_eq!(shield.label(), Some(t!("watch.shielded")));
        }
    }
    if let Some(tree) = tree(w) {
        assert_eq!(tree.to_string().contains(total), revealed, "unexpected amount visibility");
        if revealed {
            for row in tree["nodes"].as_object().unwrap().values() {
                assert_ne!(row["aria"]["role"], "Button", "actions during peek: {row}");
            }
        }
    }
}

pub(super) fn holdings(w: &Window) {
    let total = w.find("capital-total");
    assert_eq!(total.label(), Some(t!("watch.subtotal")));
    assert!(total.value().unwrap().ends_with(" CNY"));
    assert_eq!(w.find("capital-assets").selected(), Some(true));
    assert!(w.find("capital-why").value().unwrap().contains(t!("capital.positive")));
    if let Some(tree) = tree(w) {
        let nodes = tree["nodes"].as_object().unwrap();
        assert!(nodes.values().any(|node| {
            let aria = &node["aria"];
            aria["role"] == "Image"
                && aria["label"] == t!("capital.group")
                && aria["description"]
                    .as_str()
                    .is_some_and(|s| s.contains("BTC") && s.contains("CNY"))
        }));
    }
}

pub(super) fn market(w: &Window, items: &[crate::model::Instrument]) {
    let Some(tree) = tree(w) else { return };
    let nodes = tree["nodes"].as_object().unwrap();
    let readings = nodes
        .values()
        .filter(|node| {
            node["aria"]["role"] == "ListItem" && node["aria"]["size_of_set"] == items.len()
        })
        .collect::<Vec<_>>();
    assert_eq!(readings.len(), items.len());
    let mut identities = HashSet::new();
    for node in readings {
        let aria = &node["aria"];
        assert!(identities.insert(node["accesskit_id"].as_str().unwrap()));
        let i = aria["position_in_set"].as_u64().unwrap() as usize - 1;
        assert!(aria["label"].as_str().unwrap().starts_with(&items[i].pair_label()));
        assert!(!aria["value"].as_str().unwrap().is_empty());
    }
}
