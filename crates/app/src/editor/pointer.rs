use egui::{Context, Event, InputState, Modifiers, PointerButton, Response};
use scattershot_core::{AnnotationId, Document, Point, Rect, Shape};

use crate::config::CopyModifier;

use super::gesture::{self, ActiveGesture, ArrowEnd, Gesture, Handle};
use super::tool::{ShapeKind, Tool};
use super::view::View;
use super::{Editor, Selection};

/// Screen points, so handles remain reachable however far the view zooms out.
const GRAB_RADIUS: f32 = 8.0;

/// Screen points, so snapping has the same reach at every zoom level.
const SNAP_THRESHOLD: f32 = 6.0;

/// How far outside a mark's visible parts a press still selects it, in screen points.
pub(super) const HIT_SLOP: f32 = 4.0;

/// Screen points, independent of the screenshot resolution or canvas zoom.
const STROKE_SAMPLE_SPACING: f32 = 1.0;

/// Screen points, so a jitter at high zoom is still discarded.
const MIN_STROKE_EXTENT: f32 = 8.0;

impl Editor {
    pub(super) fn handle_pointer(&mut self, ctx: &Context, response: &Response) {
        let view = self.viewport.view();
        let pointer = response
            .interact_pointer_pos()
            .or(response.hover_pos())
            .map(|pointer| view.to_image(pointer));
        let stopped = response.drag_stopped_by(PointerButton::Primary);
        if let Some(pointer) = pointer {
            let started = response.drag_started_by(PointerButton::Primary);
            if started {
                let press = ctx
                    .input(|input| input.pointer.press_origin())
                    .map_or(pointer, |press| view.to_image(press));
                self.begin_drag(ctx, press, pointer);
                ctx.request_repaint();
            }
            if (response.dragged_by(PointerButton::Primary) || stopped)
                && let Some(active) = &mut self.gesture
            {
                ctx.input(|input| {
                    let modifiers = input.modifiers;
                    if let ActiveGesture::Mark {
                        gesture: gesture @ Gesture::DrawStroke { .. },
                        ..
                    } = active
                    {
                        if !sample_stroke_events(gesture, &mut self.document, view, input, started)
                        {
                            gesture.update(&mut self.document, pointer, modifiers);
                        }
                    } else {
                        // Command turns snapping off, except in a copy drag
                        // where it is the modifier held to make the copies.
                        let held_for_copies = self.keys.copy_drag == CopyModifier::Command
                            && matches!(active, ActiveGesture::Layer(drag) if drag.moves_copies());
                        let bypass = modifiers.command && !held_for_copies;
                        let snap_threshold = (self.smart_guides && !bypass)
                            .then(|| view.length_to_image(SNAP_THRESHOLD));
                        active.update(&mut self.document, pointer, modifiers, snap_threshold);
                    }
                });
            }
            if response.clicked_by(PointerButton::Primary) {
                self.click(ctx, pointer, response.double_clicked());
                ctx.request_repaint();
            }
        }
        if stopped {
            if let Some(ActiveGesture::Marquee { bounds, anchor }) = self.gesture {
                self.gesture = None;
                let additive = ctx.input(release_modifiers).shift;
                self.select_in_marquee(bounds, anchor, additive);
            } else if let Some(ActiveGesture::Crop { bounds, .. }) = self.gesture {
                self.gesture = None;
                if bounds.width() > 0.0 && bounds.height() > 0.0 && bounds != self.document.frame()
                {
                    self.history.record(&self.document);
                    self.document.set_crop(bounds);
                    self.history.settle(&self.document);
                    self.set_tool(Tool::Select);
                }
            } else {
                self.finish_drag();
            }
        } else if response.drag_stopped() {
            self.cancel_drag();
        }
    }

    fn begin_drag(&mut self, ctx: &Context, press: Point, pointer: Point) {
        self.finish_text_entry();
        let frame = self.document.frame();
        if self.tool == Tool::Crop {
            if frame.contains(press) {
                let anchor = press.rounded();
                self.gesture = Some(ActiveGesture::Crop {
                    anchor,
                    bounds: Rect::from_corners(anchor, anchor),
                });
            }
            return;
        }
        if self.document.crop().is_some() && !frame.contains(press) {
            return;
        }
        if self.tool != Tool::Draw
            && let Some((id, handle)) = self.grabbed_handle(press)
        {
            let annotation = self.document.get(id).expect("the selection exists");
            let gesture = Gesture::grab(annotation, handle);
            self.history.record(&self.document);
            self.gesture = Some(ActiveGesture::Mark {
                gesture,
                creating: false,
            });
            return;
        }

        if matches!(self.tool, Tool::Select | Tool::Text) {
            let modifiers = ctx.input(|input| input.modifiers);
            let copy = self.tool == Tool::Select && self.keys.copy_drag.is_held(modifiers);
            if let Some(hit) = self.hit_mark(ctx, press) {
                self.clear_layer_selection_notice();
                self.history.record(&self.document);
                let id = if copy {
                    let original = self.document.get(hit).expect("the hit mark exists");
                    let (style, shape) = (original.style, original.shape.clone());
                    self.document.add(style, shape)
                } else {
                    self.document.raise_mark(hit);
                    hit
                };
                self.selection = Some(Selection::Mark(id));
                self.gesture = Some(ActiveGesture::Mark {
                    gesture: Gesture::Move { id, last: press },
                    creating: false,
                });
            } else if self.tool == Tool::Select {
                if copy && let Some(drag) = self.grab_copies(press) {
                    self.gesture = Some(drag);
                } else {
                    let radius = self.viewport.view().length_to_image(GRAB_RADIUS);
                    self.gesture = self.grab_layer_or_marquee(press, radius, modifiers.shift);
                    if matches!(self.gesture, Some(ActiveGesture::Layer(_))) {
                        self.history.record(&self.document);
                    }
                }
            } else {
                self.selection = None;
            }
            return;
        }

        let press = gesture::clamp_to_frame(press, frame);
        let pointer = gesture::clamp_to_frame(pointer, frame);
        let shape = match self.tool {
            Tool::Arrow => Shape::Arrow {
                from: press,
                to: pointer,
            },
            Tool::Outline | Tool::Filled => {
                let rect = Rect::from_corners(press, pointer);
                let filled = self.tool == Tool::Filled;
                match self.shape_kind {
                    ShapeKind::Rect => Shape::Rect { rect, filled },
                    ShapeKind::Ellipse => Shape::Ellipse { rect, filled },
                }
            }
            Tool::Draw => Shape::Stroke {
                points: vec![press],
            },
            Tool::Select | Tool::Text | Tool::Crop => {
                unreachable!("these tools do not draw on drag")
            }
        };

        self.history.record(&self.document);
        let id = self.document.add(self.style, shape);
        let gesture = match self.tool {
            Tool::Arrow => Gesture::ArrowEnd {
                id,
                end: ArrowEnd::To,
            },
            Tool::Outline | Tool::Filled => Gesture::DrawShape { id, anchor: press },
            Tool::Draw => Gesture::DrawStroke {
                id,
                spacing: self.viewport.view().length_to_image(STROKE_SAMPLE_SPACING),
            },
            Tool::Select | Tool::Text | Tool::Crop => unreachable!("these tools do not draw"),
        };
        self.selection = Some(Selection::Mark(id));
        self.gesture = Some(ActiveGesture::Mark {
            gesture,
            creating: true,
        });
    }

    pub(super) fn finish_drag(&mut self) {
        let Some(active) = self.gesture.take() else {
            return;
        };
        if matches!(
            active,
            ActiveGesture::Marquee { .. } | ActiveGesture::Crop { .. }
        ) {
            return;
        }
        if let ActiveGesture::Mark {
            gesture,
            creating: true,
        } = active
        {
            let id = gesture.id();
            let annotation = self.document.get(id).expect("the drawn mark exists");
            let minimum = self.viewport.view().length_to_image(MIN_STROKE_EXTENT);
            if gesture::is_accidental(annotation, minimum) {
                self.document.remove(id);
                self.selection = None;
            }
        }
        if matches!(active, ActiveGesture::Layer(_)) {
            self.document.prune_layer_order();
        }
        self.history.settle(&self.document);
    }

    pub(super) fn cancel_drag(&mut self) -> bool {
        let Some(active) = self.gesture.take() else {
            return false;
        };
        if !matches!(
            active,
            ActiveGesture::Marquee { .. } | ActiveGesture::Crop { .. }
        ) {
            self.history.cancel(&mut self.document);
            self.drop_stale_selection();
        }
        true
    }

    fn click(&mut self, ctx: &Context, point: Point, double: bool) {
        if self.text_entry.is_some() {
            self.finish_text_entry();
            // With the Text tool, clicking away only finishes typing, so it
            // does not also start a new mark.
            if self.tool == Tool::Text {
                return;
            }
        }
        let frame = self.document.frame();
        if self.document.crop().is_some() && !frame.contains(point) {
            self.selection = None;
            self.clear_layer_selection_notice();
            return;
        }

        match self.tool {
            Tool::Select => {
                if let Some(id) = self.hit_mark(ctx, point) {
                    self.clear_layer_selection_notice();
                    self.selection = Some(Selection::Mark(id));
                    if double {
                        self.edit_text(id);
                    }
                } else {
                    self.click_layer(point, ctx.input(release_modifiers), double);
                }
            }
            Tool::Draw | Tool::Crop => {}
            Tool::Arrow | Tool::Outline | Tool::Filled => {
                self.selection = self.hit_mark(ctx, point).map(Selection::Mark);
            }
            Tool::Text => {
                let hit_text = self.hit_mark(ctx, point).filter(|id| {
                    matches!(
                        self.document.get(*id).map(|annotation| &annotation.shape),
                        Some(Shape::Text { .. })
                    )
                });
                match hit_text {
                    Some(id) => self.edit_text(id),
                    None => self.add_text(gesture::clamp_to_frame(point, frame)),
                }
            }
        }
    }

    fn grabbed_handle(&self, press: Point) -> Option<(AnnotationId, Handle)> {
        let radius = self.viewport.view().length_to_image(GRAB_RADIUS);
        let &Selection::Mark(id) = self.selection.as_ref()? else {
            return None;
        };
        let annotation = self.document.get(id)?;
        gesture::handles(annotation)
            .into_iter()
            .find(|(_, point)| point.distance(press) <= radius)
            .map(|(handle, _)| (annotation.id, handle))
    }

    pub(super) fn hit_mark(&mut self, ctx: &Context, point: Point) -> Option<AnnotationId> {
        let tolerance = self.viewport.view().length_to_image(HIT_SLOP);
        let (rank, id) = self
            .document
            .stacked_marks()
            .rev()
            .find_map(|(rank, annotation)| {
                let sprite = self.sprites.place(ctx, annotation);
                gesture::hits(annotation, sprite, point, tolerance).then_some((rank, annotation.id))
            })?;
        let layer_rank = if self.document.has_raised_layers() {
            super::layers::hit(&self.document, point).map_or(0, |id| self.document.layer_rank(id))
        } else {
            0
        };
        (rank > layer_rank).then_some(id)
    }
}

fn release_modifiers(input: &InputState) -> Modifiers {
    // A modifier may be released later in the same input frame.
    input
        .events
        .iter()
        .rev()
        .find_map(|event| match event {
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed: false,
                modifiers,
                ..
            } => Some(*modifiers),
            _ => None,
        })
        .unwrap_or(input.modifiers)
}

/// Returns whether a release was sampled, so subsequent hover positions are ignored.
fn sample_stroke_events(
    gesture: &mut Gesture,
    document: &mut Document,
    view: View,
    input: &InputState,
    started: bool,
) -> bool {
    let after_press = if started {
        input
            .events
            .iter()
            .rposition(|event| {
                matches!(
                    event,
                    Event::PointerButton {
                        button: PointerButton::Primary,
                        pressed: true,
                        ..
                    }
                )
            })
            .map_or(0, |index| index + 1)
    } else {
        0
    };
    for event in &input.events[after_press..] {
        match event {
            Event::PointerMoved(position) => {
                gesture.update(document, view.to_image(*position), input.modifiers);
            }
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed: false,
                pos,
                modifiers,
            } => {
                gesture.update(document, view.to_image(*pos), *modifiers);
                return true;
            }
            _ => {}
        }
    }
    false
}
