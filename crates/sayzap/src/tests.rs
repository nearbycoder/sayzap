//! Headless UI tests: the real views driven through Rune's Runtime (no window, virtual clock).

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::scenes;
use crate::state::*;

fn rt_with(scene: fn(&mut Ui), dark: bool) -> Runtime<Ui> {
    let mut ui = Ui::new(sayzap_core::settings::Settings::default());
    scene(&mut ui);
    let mut rt = Runtime::new(ui, crate::ui::view, (960.0, 700.0), Env::new(dark, 2.0));
    rt.frame(0.0);
    rt
}

fn click(rt: &mut Runtime<Ui>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key:?}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

fn texts(rt: &mut Runtime<Ui>) -> String {
    rt.elements().into_iter().filter_map(|e| e.text).collect::<Vec<_>>().join(" | ")
}

#[test]
fn every_scene_builds_in_both_themes() {
    for (name, scene) in scenes::SCENES {
        for dark in [false, true] {
            let mut rt = rt_with(*scene, dark);
            assert!(rt.elements().len() > 10, "{name} rendered almost nothing");
            let a11y = rt.accessibility_json();
            assert!(a11y.to_string().len() > 100, "{name} has an accessibility tree");
        }
    }
}
