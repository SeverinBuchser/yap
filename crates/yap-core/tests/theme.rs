//! Seam A: Themes, in-process: the built-in Aura Dark and Aura Light, the `theme` Setting and how it's
//! resolved, your own theme files in `themes/` next to your settings file, and following edits to them.

use std::path::Path;
use std::sync::{Arc, Mutex};

use yap_core::{Appearance, COLORS, OpenWorkspace, Theme, builtin_themes};

mod common;

use common::Folder;
use common::session::wait_until;

/// A home with the folder `a`, and a settings file holding `settings`, opened as `a`.
fn open(home: &Folder, settings: &str) -> Arc<OpenWorkspace> {
    home.write("a/file.txt", "a");
    home.write("config/settings.json", settings);
    OpenWorkspace::open(&home.path().join("a"), Some(home.path().join("config/settings.json"))).unwrap()
}

fn theme_file(home: &Folder, name: &str, text: &str) {
    home.write(&format!("config/themes/{name}"), text);
}

fn notices(open: &OpenWorkspace) -> Arc<Mutex<Vec<String>>> {
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let hears = Arc::clone(&heard);
    open.listen(move |notices| hears.lock().unwrap().extend(notices));
    heard
}

fn wait_for_notice(heard: &Mutex<Vec<String>>, text: &str) {
    wait_until(|| heard.lock().unwrap().iter().any(|n| n.contains(text)), &format!("never heard {text:?}"));
}

fn color<'a>(theme: &'a Theme, key: &str) -> &'a str {
    theme.colors.get(key).unwrap_or_else(|| panic!("no colour {key}"))
}

const PAPER: &str = r##"{ "themes": [
  { "name": "Paper", "appearance": "light",
    "colors": { "background": "#fdfdf6", "accent": "#7b3fa0", "terminal": { "red": "#c0392b" } } }
] }"##;

#[test]
fn the_default_theme_is_aura_dark_as_yap_always_looked() {
    let home = Folder::new();

    let theme = open(&home, "{}").theme();

    assert_eq!((theme.name.as_str(), theme.appearance), ("Aura Dark", Appearance::Dark));
    assert_eq!(color(&theme, "background"), "#15141b");
    assert_eq!(color(&theme, "accent"), "#a277ff");
    assert_eq!(color(&theme, "terminal.foreground"), "#cdccce");
}

#[test]
fn yap_ships_aura_dark_and_aura_light_in_one_file() {
    let built_in = builtin_themes();

    let names: Vec<_> = built_in.iter().map(|t| (t.name.as_str(), t.appearance)).collect();

    assert_eq!(names, [("Aura Dark", Appearance::Dark), ("Aura Light", Appearance::Light)]);
}

#[test]
fn every_built_in_theme_sets_every_colour() {
    for theme in builtin_themes() {
        for key in COLORS {
            let value = color(&theme, key);
            assert!(value.starts_with('#'), "{} {key}: {value}", theme.name);
        }
        assert_eq!(theme.colors.len(), COLORS.len(), "{} sets a colour that isn't listed", theme.name);
    }
}

#[test]
fn the_docs_list_every_colour() {
    let docs = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/themes.md")).unwrap();

    let missing: Vec<_> = COLORS.iter().filter(|key| !docs.contains(&format!("`{key}`"))).collect();

    assert!(missing.is_empty(), "docs/themes.md doesn't list {missing:?}");
}

/// The contrast ratio of two `#rrggbb` colours, as WCAG 2.1 defines it.
fn contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex: &str| {
        let channel = |at: usize| {
            let c = f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap()) / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn aura_light_text_has_at_least_4_5_to_1_contrast_with_what_its_drawn_on() {
    let light = builtin_themes().into_iter().find(|t| t.name == "Aura Light").unwrap();
    let c = |key: &str| color(&light, key).to_owned();
    let mut pairs = Vec::new();
    for surface in ["background", "raised", "panel"] {
        for text in ["text", "textDim", "textMuted", "prose"] {
            pairs.push((text.to_owned(), surface.to_owned(), 4.5));
        }
        for accent in ["accent", "highlight", "success", "warning", "info", "error"] {
            pairs.push((accent.to_owned(), surface.to_owned(), 4.5));
        }
    }
    for fill in ["accent", "highlight", "success", "warning", "error"] {
        pairs.push(("onAccent".to_owned(), fill.to_owned(), 4.5));
    }
    pairs.push(("onTooltip".to_owned(), "tooltip".to_owned(), 4.5));
    pairs.push(("text".to_owned(), "findMatch".to_owned(), 4.5));
    // Line numbers are decoration: 3 to 1 is the WCAG minimum for those.
    pairs.push(("textFaint".to_owned(), "background".to_owned(), 3.0));
    for key in COLORS.iter().filter(|k| k.starts_with("syntax.")) {
        pairs.push(((*key).to_owned(), "background".to_owned(), 4.5));
    }
    for key in COLORS.iter().filter(|k| k.starts_with("terminal.")) {
        let ink =
            !["background", "cursorAccent", "selection", "cursor"].iter().any(|n| *key == format!("terminal.{n}"));
        if ink {
            pairs.push(((*key).to_owned(), "terminal.background".to_owned(), 4.5));
        }
    }

    for (text, surface, minimum) in pairs {
        let ratio = contrast(&c(&text), &c(&surface));
        assert!(ratio >= minimum, "{text} on {surface} is {ratio:.2}:1, under {minimum}:1");
    }
}

#[test]
fn the_setting_names_a_theme() {
    let home = Folder::new();

    let theme = open(&home, r#"{ "theme": "Aura Light" }"#).theme();

    assert_eq!((theme.name.as_str(), theme.appearance), ("Aura Light", Appearance::Light));
}

#[test]
fn the_setting_pairs_a_theme_for_light_with_one_for_dark_and_a_mode_picks() {
    let home = Folder::new();
    theme_file(&home, "paper.json", PAPER);
    let pick = |mode: &str| {
        let setting = format!(r#"{{ "theme": {{ "mode": "{mode}", "light": "Paper", "dark": "Aura Dark" }} }}"#);
        open(&home, &setting).theme().name
    };

    assert_eq!((pick("light"), pick("dark")), ("Paper".to_owned(), "Aura Dark".to_owned()));
}

#[test]
fn system_mode_follows_the_systems_appearance_as_it_changes() {
    let home = Folder::new();
    let open = open(&home, r#"{ "theme": { "mode": "system", "light": "Aura Light", "dark": "Aura Dark" } }"#);
    open.set_system_appearance(Appearance::Dark);
    assert!(open.follows_system());
    let before = open.theme().name;

    open.set_system_appearance(Appearance::Light);

    assert_eq!((before.as_str(), open.theme().name.as_str()), ("Aura Dark", "Aura Light"));
}

#[test]
fn a_change_of_the_system_appearance_is_heard_only_when_the_theme_follows_it() {
    let home = Folder::new();
    let following = open(&home, r#"{ "theme": { "mode": "system" } }"#);
    let fixed = open(&home, r#"{ "theme": "Aura Dark" }"#);
    let heard: Arc<Mutex<u32>> = Arc::default();
    for open in [&following, &fixed] {
        let heard = Arc::clone(&heard);
        open.listen(move |_| *heard.lock().unwrap() += 1);
    }

    following.set_system_appearance(Appearance::Light);
    fixed.set_system_appearance(Appearance::Light);

    assert_eq!(*heard.lock().unwrap(), 1);
    assert!(!fixed.follows_system());
}

#[test]
fn a_mode_with_no_theme_for_light_or_dark_uses_aura() {
    let home = Folder::new();
    let open = open(&home, r#"{ "theme": { "mode": "system" } }"#);

    open.set_system_appearance(Appearance::Light);
    let light = open.theme().name;
    open.set_system_appearance(Appearance::Dark);

    assert_eq!((light.as_str(), open.theme().name.as_str()), ("Aura Light", "Aura Dark"));
}

#[test]
fn a_workspace_file_sets_the_theme_over_yours() {
    let home = Folder::new();
    home.write("a/file.txt", "a");
    home.write("config/settings.json", r#"{ "theme": "Aura Dark" }"#);
    home.write("app.yap-workspace", r#"{ "folders": [{ "path": "a" }], "theme": "Aura Light" }"#);
    home.write("code.code-workspace", r#"{ "folders": [{ "path": "a" }], "settings": { "yap.theme": "Aura Light" } }"#);
    let settings = Some(home.path().join("config/settings.json"));

    let yap = OpenWorkspace::open(&home.path().join("app.yap-workspace"), settings.clone()).unwrap();
    let code = OpenWorkspace::open(&home.path().join("code.code-workspace"), settings).unwrap();

    assert_eq!((yap.theme().name.as_str(), code.theme().name.as_str()), ("Aura Light", "Aura Light"));
}

#[test]
fn a_theme_that_doesnt_exist_falls_back_to_aura_dark_and_says_so() {
    let home = Folder::new();
    let open = open(&home, r#"{ "theme": "Nope" }"#);

    let heard = notices(&open);

    assert_eq!(open.theme().name, "Aura Dark");
    let heard = heard.lock().unwrap();
    assert!(heard.iter().any(|n| n.contains("\"Nope\"") && n.contains("Aura Dark")), "{heard:?}");
}

#[test]
fn an_unknown_theme_for_light_falls_back_to_aura_light() {
    let home = Folder::new();
    let open = open(&home, r#"{ "theme": { "mode": "light", "light": "Nope", "dark": "Aura Dark" } }"#);

    assert_eq!(open.theme().name, "Aura Light");
}

#[test]
fn a_setting_thats_neither_a_name_nor_a_pair_is_ignored_and_said() {
    let home = Folder::new();
    let open = open(&home, r#"{ "theme": { "mode": "sepia" } }"#);

    let heard = notices(&open);

    assert_eq!(open.theme().name, "Aura Dark");
    assert!(heard.lock().unwrap().iter().any(|n| n.contains("theme should be")));
}

#[test]
fn your_theme_names_only_the_colours_it_changes_and_the_rest_come_from_aura_of_its_kind() {
    let home = Folder::new();
    theme_file(&home, "paper.json", PAPER);

    let paper = open(&home, r#"{ "theme": "Paper" }"#).theme();

    let light = builtin_themes().into_iter().find(|t| t.name == "Aura Light").unwrap();
    assert_eq!(paper.appearance, Appearance::Light);
    assert_eq!((color(&paper, "background"), color(&paper, "terminal.red")), ("#fdfdf6", "#c0392b"));
    assert_eq!(color(&paper, "text"), color(&light, "text"));
    assert_eq!(color(&paper, "terminal.green"), color(&light, "terminal.green"));
}

#[test]
fn a_dark_theme_gets_the_colours_it_leaves_out_from_aura_dark() {
    let home = Folder::new();
    theme_file(
        &home,
        "night.json",
        r##"{ "themes": [{ "name": "Night", "appearance": "dark", "colors": { "accent": "#00ff00" } }] }"##,
    );

    let night = open(&home, r#"{ "theme": "Night" }"#).theme();

    assert_eq!((color(&night, "accent"), color(&night, "background")), ("#00ff00", "#15141b"));
}

#[test]
fn a_file_holds_several_themes() {
    let home = Folder::new();
    theme_file(
        &home,
        "two.json",
        r##"{ "themes": [
          { "name": "One", "appearance": "dark", "colors": {} },
          { "name": "Two", "appearance": "light", "colors": {} } ] }"##,
    );

    let names: Vec<_> = open(&home, "{}").themes().into_iter().map(|t| t.name).collect();

    assert_eq!(names, ["Aura Dark", "Aura Light", "One", "Two"]);
}

#[test]
fn your_theme_wins_over_a_built_in_one_of_the_same_name() {
    let home = Folder::new();
    theme_file(
        &home,
        "mine.json",
        r##"{ "themes": [{ "name": "Aura Dark", "appearance": "dark", "colors": { "accent": "#ff00ff" } }] }"##,
    );

    let open = open(&home, "{}");

    assert_eq!(color(&open.theme(), "accent"), "#ff00ff");
    assert_eq!(open.themes().iter().filter(|t| t.name == "Aura Dark").count(), 1);
}

#[test]
fn saving_a_theme_file_repaints_the_window_at_once() {
    let home = Folder::new();
    theme_file(&home, "paper.json", PAPER);
    let open = open(&home, r#"{ "theme": "Paper" }"#);
    let heard: Arc<Mutex<u32>> = Arc::default();
    let counts = Arc::clone(&heard);
    open.listen(move |_| *counts.lock().unwrap() += 1);

    theme_file(&home, "paper.json", &PAPER.replace("#fdfdf6", "#ffffff"));

    wait_until(|| color(&open.theme(), "background") == "#ffffff", "the edit never applied");
    wait_until(|| *heard.lock().unwrap() > 0, "the window never heard of it");
}

#[test]
fn a_new_theme_file_is_picked_up_without_restarting() {
    let home = Folder::new();
    std::fs::create_dir_all(home.path().join("config/themes")).unwrap();
    let open = open(&home, r#"{ "theme": "Paper" }"#);
    let heard = notices(&open);
    wait_for_notice(&heard, "\"Paper\"");

    theme_file(&home, "paper.json", PAPER);

    wait_until(|| open.theme().name == "Paper", "the new file never applied");
}

#[test]
fn a_theme_file_that_breaks_keeps_its_last_good_version_and_says_why() {
    let home = Folder::new();
    theme_file(&home, "paper.json", PAPER);
    let open = open(&home, r#"{ "theme": "Paper" }"#);
    let heard = notices(&open);

    theme_file(&home, "paper.json", "{ nope");

    wait_for_notice(&heard, "paper.json");
    wait_for_notice(&heard, "isn't valid JSON");
    assert_eq!(color(&open.theme(), "background"), "#fdfdf6");
}

#[test]
fn a_bad_colour_is_ignored_and_said_and_the_rest_of_the_theme_counts() {
    let home = Folder::new();
    theme_file(
        &home,
        "paper.json",
        r##"{ "themes": [{ "name": "Paper", "appearance": "light",
              "colors": { "background": "cream", "accent": "#7b3fa0", "bakground": "#fff" } }] }"##,
    );

    let open = open(&home, r#"{ "theme": "Paper" }"#);
    let heard = notices(&open);

    let paper = open.theme();
    assert_eq!((color(&paper, "accent"), color(&paper, "background")), ("#7b3fa0", "#fbfaff"));
    let heard = heard.lock().unwrap();
    assert!(heard.iter().any(|n| n.contains("background") && n.contains("\"cream\"")), "{heard:?}");
    assert!(heard.iter().any(|n| n.contains("unknown colour") && n.contains("bakground")), "{heard:?}");
}

#[test]
fn a_theme_without_a_name_or_an_appearance_is_left_out_and_said() {
    let home = Folder::new();
    theme_file(
        &home,
        "odd.json",
        r##"{ "themes": [{ "colors": {} }, { "name": "Odd", "appearance": "sepia", "colors": {} }] }"##,
    );
    let open = open(&home, "{}");

    let heard = notices(&open);

    assert_eq!(open.themes().len(), 2);
    let heard = heard.lock().unwrap();
    assert!(heard.iter().any(|n| n.contains("needs a name")), "{heard:?}");
    assert!(heard.iter().any(|n| n.contains("\"Odd\"") && n.contains("appearance")), "{heard:?}");
}

#[test]
fn deleting_a_theme_file_takes_its_themes_away_and_the_setting_falls_back() {
    let home = Folder::new();
    theme_file(&home, "paper.json", PAPER);
    let open = open(&home, r#"{ "theme": "Paper" }"#);
    let heard = notices(&open);

    std::fs::remove_file(home.path().join("config/themes/paper.json")).unwrap();

    wait_until(|| open.theme().name == "Aura Dark", "the file's removal never applied");
    wait_for_notice(&heard, "\"Paper\"");
}

#[test]
fn only_json_files_in_the_themes_folder_count() {
    let home = Folder::new();
    theme_file(&home, "notes.txt", PAPER);

    let open = open(&home, "{}");

    assert_eq!(open.themes().len(), 2);
}

#[test]
fn a_colour_is_read_as_red_green_blue_and_alpha_for_the_native_window() {
    let theme = builtin_themes().remove(0);

    assert_eq!(theme.rgba("canvas"), Some([0x0d, 0x0c, 0x12, 0xff]));
    assert_eq!(theme.rgba("terminal.selection"), Some([0x3d, 0x37, 0x5e, 0x7f]));
    assert_eq!(theme.rgba("nope"), None);
}

#[test]
fn the_colours_are_css_variables_named_yap_dash_the_colour() {
    let theme = builtin_themes().remove(0);

    let variables: std::collections::HashMap<_, _> = theme.variables().into_iter().collect();

    assert_eq!(variables["--yap-card-border"], "#26233a");
    assert_eq!(variables["--yap-terminal-bright-red"], "#ffca85");
    assert_eq!(variables["--yap-syntax-keyword"], "#a277ff");
    assert_eq!(variables.len(), COLORS.len());
}
