use egui::{Context, Event, PointerButton, Response};
use scattershot_core::{AnnotationId, NoteTarget, Point, Rect, Shape};

use super::gesture::{self, ActiveGesture, ArrowEnd, Gesture, Handle};
use super::text_entry::{EntryTarget, TextEntry};
use super::tool::Tool;
use super::{Editor, Selection};

/// Screen points, so handles remain reachable however far the view zooms out.
const GRAB_RADIUS: f32 = 8.0;

/// Screen points, so snapping has the same reach at every zoom level.
const SNAP_THRESHOLD: f32 = 6.0;

/// How far outside a mark's visible parts a press still selects it, in screen points.
const HIT_SLOP: f32 = 4.0;

impl Editor {
    pub(super) fn handle_pointer(&mut self, ctx: &Context, response: &Response) {
        let view = self.viewport.view();
        let pointer = response
            .interact_pointer_pos()
            .or(response.hover_pos())
            .map(|pointer| view.to_image(pointer));
        let stopped = response.drag_stopped_by(PointerButton::Primary);
        if let Some(pointer) = pointer {
            if response.drag_started_by(PointerButton::Primary) {
                let press = ctx
                    .input(|input| input.pointer.press_origin())
                    .map_or(pointer, |press| view.to_image(press));
                self.begin_drag(ctx, press, pointer);
                ctx.request_repaint();
            }
            if (response.dragged_by(PointerButton::Primary) || stopped)
                && let Some(active) = &mut self.gesture
            {
                let modifiers = ctx.input(|input| input.modifiers);
                let snap_threshold = (self.smart_guides && !modifiers.command)
                    .then(|| view.length_to_image(SNAP_THRESHOLD));
                active.update(&mut self.document, pointer, modifiers.shift, snap_threshold);
            }
            if response.clicked_by(PointerButton::Primary) {
                self.click(ctx, pointer, response.double_clicked());
                ctx.request_repaint();
            }
        }
        if stopped {
            self.finish_drag();
        } else if response.drag_stopped() {
            self.cancel_drag();
        }
    }

    fn begin_drag(&mut self, ctx: &Context, press: Point, pointer: Point) {
        self.finish_text_entry();
        if self.tool == Tool::Layers {
            let radius = self.viewport.view().length_to_image(GRAB_RADIUS);
            let shift = ctx.input(|input| input.modifiers.shift);
            if let Some(drag) = self.grab_layer(press, radius, shift) {
                self.history.record(&self.document);
                self.gesture = Some(ActiveGesture::Layer(drag));
            }
            return;
        }
        if let Some((id, handle)) = self.grabbed_handle(press) {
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
            let hit = self.hit(ctx, press);
            self.selection = hit.map(Selection::Mark);
            if let Some(id) = hit {
                self.history.record(&self.document);
                self.gesture = Some(ActiveGesture::Mark {
                    gesture: Gesture::Move { id, last: press },
                    creating: false,
                });
            }
            return;
        }

        let image = self.document.size();
        let press = gesture::clamp_to_image(press, image);
        let pointer = gesture::clamp_to_image(pointer, image);
        let shape = match self.tool {
            Tool::Arrow => Shape::Arrow {
                from: press,
                to: pointer,
            },
            Tool::Box => Shape::Box {
                rect: Rect::from_corners(press, pointer),
            },
            Tool::Note => Shape::Note {
                target: NoteTarget::Region(Rect::from_corners(press, pointer)),
                comment: String::new(),
            },
            Tool::Select | Tool::Text | Tool::Layers => {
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
            _ => Gesture::Resize {
                id,
                anchor: press,
                original: None,
            },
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
        if let ActiveGesture::Mark {
            gesture,
            creating: true,
        } = active
        {
            let id = gesture.id();
            let annotation = self.document.get_mut(id).expect("the drawn mark exists");
            let accidental = gesture::is_accidental(annotation);
            if let Shape::Note { target, .. } = &mut annotation.shape {
                // A note dragged too small to be a region was meant as a pin.
                if accidental && let Gesture::Resize { anchor, .. } = gesture {
                    *target = NoteTarget::Point(anchor);
                }
                // The comment settles this record so undo removes the note and comment together.
                self.text_entry = Some(TextEntry::new(EntryTarget::Mark(id), String::new()));
                return;
            }
            if accidental {
                self.document.remove(id);
                self.selection = None;
            }
        }
        self.history.settle(&self.document);
    }

    pub(super) fn cancel_drag(&mut self) -> bool {
        if self.gesture.take().is_none() {
            return false;
        }
        self.history.cancel(&mut self.document);
        self.drop_stale_selection();
        true
    }

    fn click(&mut self, ctx: &Context, point: Point, double: bool) {
        // A click away from an open entry only closes it, rather than also pinning a mark.
        if self.text_entry.is_some() {
            self.finish_text_entry();
            return;
        }

        match self.tool {
            Tool::Layers => {
                // A modifier may be released later in the same input frame.
                let modifiers = ctx.input(|input| {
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
                });
                self.click_layer(point, modifiers, double);
            }
            Tool::Select | Tool::Arrow | Tool::Box => {
                let hit = self.hit(ctx, point);
                self.selection = hit.map(Selection::Mark);
                if self.tool == Tool::Select
                    && double
                    && let Some(id) = hit
                {
                    self.edit_text(id);
                }
            }
            Tool::Note => self.add_with_entry(Shape::Note {
                target: NoteTarget::Point(gesture::clamp_to_image(point, self.document.size())),
                comment: String::new(),
            }),
            Tool::Text => {
                let hit_text = self.hit(ctx, point).filter(|id| {
                    matches!(
                        self.document.get(*id).map(|annotation| &annotation.shape),
                        Some(Shape::Text { .. })
                    )
                });
                match hit_text {
                    Some(id) => self.edit_text(id),
                    None => self.add_with_entry(Shape::Text {
                        origin: gesture::clamp_to_image(point, self.document.size()),
                        text: String::new(),
                    }),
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

    /// The topmost mark under `point`.
    fn hit(&mut self, ctx: &Context, point: Point) -> Option<AnnotationId> {
        let tolerance = self.viewport.view().length_to_image(HIT_SLOP);
        let image = self.document.size();
        let mut topmost = None;
        for (annotation, number) in self.document.numbered() {
            let sprites = self.sprites.place(ctx, annotation, number, image);
            if gesture::hits(annotation, &sprites, point, tolerance) {
                topmost = Some(annotation.id);
            }
        }
        topmost
    }
}
