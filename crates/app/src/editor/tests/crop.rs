use egui::{Color32, Key, Modifiers, Shape as EguiShape, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use scattershot_core::{Layer, LayerId, LayerKind, Point, Rect};
use scattershot_render::Pixmap;

use super::{Editor, click, drag, harness, harness_with_layers, harness_with_screenshot, screen};
use crate::config::EditorSettings;
use crate::export;
use crate::screenshot::Screenshot;

fn press(harness: &mut Harness<'_, Editor>, key: Key) {
    harness.key_press(key);
    harness.run();
}

fn exported(harness: &Harness<'_, Editor>) -> Pixmap {
    let (screenshot, document) = harness.state().export_parts();
    export::render(screenshot, document)
}

#[test]
fn crop_shortcut_keeps_the_selected_pixels_and_marks_through_undo_and_redo() {
    let screenshot = Screenshot {
        name: "grid".into(),
        width: 200,
        height: 150,
        rgba: (0..150)
            .flat_map(|y| (0..200).flat_map(move |x| [x, y, 0, 255]))
            .collect(),
    };
    let settings = EditorSettings::for_test(std::env::temp_dir());
    let mut harness = harness_with_screenshot(screenshot, Vec::new(), None, settings);
    press(&mut harness, Key::F);
    let inside_start = screen(&harness, 70.0, 60.0);
    let inside_end = screen(&harness, 110.0, 90.0);
    drag(&mut harness, inside_start, inside_end);
    let original = exported(&harness);

    press(&mut harness, Key::C);
    let start = screen(&harness, 150.0, 120.0);
    let end = screen(&harness, 40.0, 30.0);
    drag(&mut harness, start, end);
    let cropped = exported(&harness);
    assert_eq!((cropped.width(), cropped.height()), (110, 90));
    assert_eq!(cropped.pixel(0, 0), original.pixel(40, 30));
    assert_eq!(cropped.pixel(44, 44), original.pixel(84, 74));
    assert_eq!(cropped.pixel(109, 89), original.pixel(149, 119));
    harness.get_by_label("110 x 90 px   100%");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(exported(&harness), original);
    harness.key_press_modifiers(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
    harness.run();
    assert_eq!(exported(&harness), cropped);
}

#[test]
fn crop_preview_cancels_and_empty_drags_leave_the_image_alone() {
    let mut harness = harness();
    harness.get_by_role_and_label(Role::Button, "Crop").click();
    harness.run();
    let start = screen(&harness, 40.0, 30.0);
    let end = screen(&harness, 150.0, 120.0);
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    harness.hover_at(end);
    harness.run();
    let cropped_out = screen(&harness, 80.0, 10.0);
    let kept = screen(&harness, 80.0, 60.0);
    let is_dimmed = |point| {
        harness.output().shapes.iter().any(|shape| {
            matches!(&shape.shape, EguiShape::Rect(rect)
            if rect.fill == Color32::from_black_alpha(140) && rect.rect.contains(point))
        })
    };
    assert!(is_dimmed(cropped_out));
    assert!(!is_dimmed(kept));
    press(&mut harness, Key::Escape);
    harness.drop_at(end);
    harness.run();

    press(&mut harness, Key::C);
    click(&mut harness, 50.0, 60.0);
    let start = screen(&harness, 40.0, 30.0);
    let flat = screen(&harness, 150.0, 30.0);
    drag(&mut harness, start, flat);
    let output = exported(&harness);
    assert_eq!((output.width(), output.height()), (400, 200));
    assert!(!harness.state().history.can_undo());
}

#[test]
fn crop_frames_both_comparison_panels_and_omits_edits_outside_them() {
    let layers = [25.0, 130.0]
        .into_iter()
        .enumerate()
        .map(|(index, x)| Layer {
            id: LayerId(index as u32),
            parent: None,
            kind: LayerKind::Region,
            source: Rect::from_origin_size(
                Point::new(x, 60.0),
                scattershot_core::Size::new(30.0, 25.0),
            ),
        });
    let mut harness = harness_with_layers(layers.collect());
    for x in [40.0, 145.0] {
        click(&mut harness, x, 72.0);
        press(&mut harness, Key::Delete);
    }
    press(&mut harness, Key::C);
    let start = screen(&harness, 100.0, 30.0);
    let end = screen(&harness, 270.0, 130.0);
    drag(&mut harness, start, end);
    let output = exported(&harness);
    assert_eq!((output.width(), output.height()), (170, 260));
    let prompt = export::copy_prompt(&harness.state().document);
    assert!(prompt.contains("170x100 crop starting at (100, 30)"));
    assert!(prompt.contains("A. Region at (130, 60)"));
    assert!(!prompt.contains("(25, 60)"));
}
