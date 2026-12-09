use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use egui::{Context, ViewportId};
use scattershot_core::{Layer, Point, Rect, Size};

use crate::capture::{Capture, DisplayCapture};

#[derive(Clone, Copy)]
pub(super) enum Candidate {
    Display,
    Window(usize),
    Region(Rect),
}

impl Candidate {
    pub(super) fn rect(self, display: &DisplayCapture, bounds: Rect) -> Rect {
        match self {
            Self::Display => bounds,
            Self::Window(index) => display.windows[index].rect,
            Self::Region(rect) => rect,
        }
    }

    pub(super) fn label(self, display: &DisplayCapture, rect: Rect) -> String {
        let size = format!("{}×{}", rect.width(), rect.height());
        match self {
            Self::Display => format!("Display · {size}"),
            Self::Region(_) => format!("Region · {size}"),
            Self::Window(index) => {
                let window = &display.windows[index];
                if window.title.is_empty() {
                    format!("{} · {size}", window.app)
                } else {
                    format!("{} - {} · {size}", window.app, window.title)
                }
            }
        }
    }
}

pub(super) fn bounds(display: &DisplayCapture) -> Rect {
    Rect::from_origin_size(
        Point::default(),
        Size::new(display.image.width as f32, display.image.height as f32),
    )
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Chain {
    window: Option<usize>,
    leaf: usize,
    region_count: usize,
}

impl Chain {
    pub(super) fn at(display: &DisplayCapture, layers: &[Layer], pointer: Point) -> Self {
        let Some(window) = display
            .windows
            .iter()
            .position(|window| window.rect.contains(pointer))
        else {
            return Self::default();
        };
        let window_rect = display.windows[window].rect;
        let inside_window =
            |rect: Rect| window_rect.contains(rect.min()) && window_rect.contains(rect.max());
        let (leaf, region_count) = layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.source.contains(pointer) && inside_window(layer.source))
            .map(|(index, _)| {
                let count = ancestors(layers, index)
                    .take_while(|&rect| inside_window(rect))
                    .count();
                (index, count)
            })
            // Detector order breaks ties in favor of the smaller hit.
            .max_by_key(|&(_, count)| count)
            .unwrap_or((0, 0));
        Self {
            window: Some(window),
            leaf,
            region_count,
        }
    }

    pub(super) fn choose(
        self,
        layers: &[Layer],
        depth: &mut Option<usize>,
        step: isize,
    ) -> Candidate {
        let max_depth = usize::from(self.window.is_some()) + self.region_count;
        let current = depth
            .unwrap_or(1)
            .min(max_depth)
            .saturating_add_signed(step)
            .min(max_depth);
        if step != 0 || depth.is_some() {
            *depth = Some(current);
        }
        match (current, self.window) {
            (0, _) | (_, None) => Candidate::Display,
            (1, Some(window)) => Candidate::Window(window),
            _ => {
                let rect = ancestors(layers, self.leaf)
                    .nth(max_depth - current)
                    .expect("depth is clamped to the candidate chain");
                Candidate::Region(rect)
            }
        }
    }
}

fn ancestors(layers: &[Layer], index: usize) -> impl Iterator<Item = Rect> {
    std::iter::successors(Some(&layers[index]), |layer| {
        layer.parent.map(|parent| &layers[parent.0 as usize])
    })
    .map(|layer| layer.source)
}

pub(super) struct Detection {
    pending: Option<Arc<Mutex<Pending>>>,
    layers: Vec<Layer>,
}

#[derive(Default)]
struct Pending {
    repaint: Option<(Context, ViewportId)>,
    layers: Option<Vec<Layer>>,
}

impl Detection {
    pub(super) fn start(capture: Arc<Capture>, index: usize, cancelled: Arc<AtomicBool>) -> Self {
        let pending = Arc::new(Mutex::new(Pending::default()));
        let result = Arc::clone(&pending);
        std::thread::spawn(move || {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let image = &capture.displays[index].image;
            let layers =
                scattershot_detect::detect_layers(image.width, image.height, &image.rgba, &[]);
            let repaint = {
                let mut result = result.lock().expect("detection handoff was poisoned");
                if cancelled.load(Ordering::Relaxed) {
                    return;
                }
                result.layers = Some(layers);
                result.repaint.take()
            };
            if let Some((ctx, viewport)) = repaint {
                ctx.request_repaint_of(viewport);
            }
        });
        Self {
            pending: Some(pending),
            layers: Vec::new(),
        }
    }

    pub(super) fn layers(&mut self, ctx: &Context) -> &[Layer] {
        if let Some(pending) = &self.pending {
            let layers = {
                let mut pending = pending.lock().expect("detection handoff was poisoned");
                if pending.repaint.is_none() && pending.layers.is_none() {
                    pending.repaint = Some((ctx.clone(), ctx.viewport_id()));
                }
                pending.layers.take()
            };
            if let Some(layers) = layers {
                self.layers = layers;
                self.pending = None;
            }
        }
        &self.layers
    }
}
