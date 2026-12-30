#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use fk_app::i18n::I18n;
use fk_app::ui::about;
use fk_app::ui::app::AppUi;
use fk_app::ui::shell::Shell;

use crate::fake::FakeController;

fn shell() -> (Harness<'static, Shell>, std::sync::Arc<FakeController>) {
    let fake = std::sync::Arc::new(FakeController::default());
    let app = AppUi::new(fake.clone(), I18n::new(Some("en-US")));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui_state(|ui, s: &mut Shell| s.ui(ui), Shell::new(app));
    h.run_steps(2);
    (h, fake)
}

#[test]
fn a_panicking_frame_shows_the_recovery_banner() {
    let (mut h, fake) = shell();
    assert!(h.query_by_label("About Fauste Keys").is_some());
    h.state_mut().app_mut().fail_next_frame();
    h.run_steps(2);
    assert!(h.state().degraded());
    assert!(
        h.query_by_label("The interface hit an error. Audio is not affected.")
            .is_some()
    );
    assert!(h.query_by_label("About Fauste Keys").is_none());
    h.get_by_label("Restart interface").click();
    h.run_steps(2);
    assert!(!h.state().degraded());
    assert!(h.query_by_label("About Fauste Keys").is_some());
    // The banner and the restart reach nothing on the audio side.
    assert!(fake.commands().is_empty());
    assert!(fake.requests().is_empty());
}

#[test]
fn about_shows_the_attribution() {
    let (mut h, _) = crate::fake::harness();
    h.get_by_label("About Fauste Keys").click();
    h.run_steps(2);
    assert_eq!(about::ATTRIBUTION, "Fauste Keys by Marc Sánchez Fauste");
    assert!(h.query_by_label(about::ATTRIBUTION).is_some());
    assert!(h.query_by_label(about::REPO_URL).is_some());
    assert_eq!(
        about::REPO_URL,
        "https://github.com/sanchezfauste/fauste-keys"
    );
    assert!(h.query_by_label_contains(about::VERSION).is_some());
    h.get_by_label("Close").click();
    h.run_steps(2);
    assert!(h.query_by_label(about::ATTRIBUTION).is_none());
}

#[test]
fn about_is_translated_but_the_attribution_is_not() {
    let (mut h, _) = crate::fake::harness_in("es-ES");
    h.get_by_label("Acerca de Fauste Keys").click();
    h.run_steps(2);
    assert!(h.query_by_label(about::ATTRIBUTION).is_some());
    assert!(h.query_by_label("Cerrar").is_some());
}

#[test]
fn escape_closes_about_without_a_panic() {
    let (mut h, fake) = crate::fake::harness();
    h.get_by_label("About Fauste Keys").click();
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label(about::ATTRIBUTION).is_none());
    assert!(
        !fake.commands().iter().any(|c| matches!(
            c,
            fk_engine::conductor::Command::Control(fk_model::control::ControlAction::Panic)
        )),
        "{:?}",
        fake.commands()
    );
}

/// Hyperlinks (About, the sound guide) only open a browser when eframe
/// is built with its `links` feature.
#[test]
fn eframe_is_built_to_open_links() {
    let manifest = include_str!("../../../../Cargo.toml");
    let eframe = manifest
        .lines()
        .find(|l| l.starts_with("eframe"))
        .expect("eframe in the workspace dependencies");
    assert!(eframe.contains("\"links\""), "{eframe}");
}

/// A zoomed window's size is kept as the window's own, not in the larger
/// points it is drawn in.
#[test]
fn the_window_comes_back_at_its_size() {
    #[derive(Default)]
    struct Kept(std::collections::HashMap<String, String>);
    impl eframe::Storage for Kept {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }
    const SAVED: &str = "(normal_geometry:(outer_position_pixels:Some((x:3.0,y:4.0)),\
        scale_factor:1.0,inner_size_points:(x:1280.0,y:800.0)),fullscreen:false,maximized:false)";
    let (mut h, _) = shell();
    let window = egui::vec2(2560.0, 1560.0);
    for _ in 0..6 {
        let zoom = h.ctx.zoom_factor();
        h.set_size(window / zoom);
        h.run_steps(1);
    }
    assert!(h.ctx.zoom_factor() > 1.5);
    let mut kept = Kept::default();
    kept.0.insert("window".to_owned(), SAVED.to_owned());
    eframe::App::save(h.state_mut(), &mut kept);
    let text = &kept.0["window"];
    let size = text.split("inner_size_points:(x:").nth(1).unwrap();
    let x: f32 = size.split(',').next().unwrap().parse().unwrap();
    assert!((x - 2560.0).abs() < 1.0, "{text}");
    assert!(text.starts_with("(normal_geometry:(outer_position_pixels:Some((x:3.0,y:4.0))"));
    assert!(
        text.ends_with("),fullscreen:false,maximized:false)"),
        "{text}"
    );
    // Anything else is left as it is.
    assert_eq!(fk_app::ui::shell::with_window_size("(none)", window), None);
}
