use egui::{Key, Modifiers};
use scattershot_core::{Layer, LayerId, LayerKind, Point, Rect};

use super::{Editor, Harness, click, harness_with_layers, type_text};

fn fixture() -> (Harness<'static, Editor>, LayerId, Rect) {
    let id = LayerId(0);
    let source = Rect::from_corners(Point::new(40.0, 40.0), Point::new(90.0, 60.0));
    let harness = harness_with_layers(vec![Layer {
        id,
        parent: None,
        source,
        kind: LayerKind::Text {
            text: "OK".into(),
            words: Vec::new(),
        },
    }]);
    (harness, id, source)
}

fn double_click_layer(harness: &mut Harness<'_, Editor>) {
    harness.run_steps(20);
    click(harness, 60.0, 50.0);
    click(harness, 60.0, 50.0);
}

#[test]
fn retyping_widens_the_layer_and_deleting_reclaims_its_original_width() {
    let (mut harness, id, source) = fixture();
    double_click_layer(&mut harness);

    type_text(&mut harness, "OK with more text");
    let editor = harness.state();
    let edit = editor.document.edit(id).unwrap();
    assert_eq!(edit.text.as_deref(), Some("OK with more text"));
    assert!(edit.target.width() > source.width());
    assert_eq!(edit.target.min(), source.min());
    assert_eq!(edit.target.height(), source.height());
    let layer = editor.document.layer(id).unwrap();
    let screenshot = &editor.screenshot;
    let placement = scattershot_render::retyped_text_placement(
        screenshot.width,
        screenshot.height,
        &screenshot.rgba,
        layer,
        edit.target,
    );
    let runs = scattershot_render::retyped_runs(
        layer,
        edit.text.as_deref().unwrap(),
        edit.target,
        placement,
    );
    assert_eq!(
        edit.target.width(),
        runs.iter().map(|run| run.right).fold(0.0, f32::max).ceil(),
    );
    let exported = scattershot_render::after(&editor.document, &screenshot.rgba);
    assert!((40..60).any(|y| {
        (90..edit.target.max().x as u32).any(|x| exported.pixel(x, y).unwrap().red() < 128)
    }));

    for _ in " with more text".chars() {
        harness.key_press(Key::Backspace);
        harness.run();
    }
    assert!(harness.state().document.edit(id).is_none());

    type_text(
        &mut harness,
        " even more text than the image can show in a single line at this size",
    );
    let editor = harness.state();
    let edit = editor.document.edit(id).unwrap();
    assert_eq!(edit.target.max().x, editor.document.width() as f32);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    type_text(&mut harness, "No");
    let edit = harness.state().document.edit(id).unwrap();
    assert_eq!(edit.target, source);
}

#[test]
fn reopening_a_widened_layer_keeps_its_width_when_typing_shorter_text() {
    let (mut harness, id, source) = fixture();
    double_click_layer(&mut harness);
    type_text(&mut harness, "a much wider line");
    harness.key_press(Key::Enter);
    harness.run();

    let widened = harness.state().document.edit(id).unwrap().target;
    assert!(widened.width() > source.width());

    double_click_layer(&mut harness);
    type_text(&mut harness, "Short");
    let edit = harness.state().document.edit(id).unwrap();
    assert_eq!(edit.text.as_deref(), Some("Short"));
    assert_eq!(edit.target, widened);
}
