use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use egui::{Context, ViewportId};
use scattershot_core::{Layer, Point, Rect, Size};

use crate::capture::{Capture, DisplayCapture, WindowFrame};

pub(super) fn front_window(windows: &[WindowFrame], pointer: Point) -> Option<(usize, Rect)> {
    windows.iter().enumerate().find_map(|(index, window)| {
        let rect = window.rect;
        rect.contains(pointer).then_some((index, rect))
    })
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
        let Some((window, window_rect)) = front_window(&display.windows, pointer) else {
            return Self::default();
        };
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

    pub(super) fn same_window(self, other: Self) -> bool {
        self.window == other.window
    }

    pub(super) fn choose(
        self,
        display: &DisplayCapture,
        layers: &[Layer],
        depth: &mut Option<usize>,
        step: isize,
    ) -> Option<Rect> {
        let Some(window) = self.window else {
            return Some(bounds(display));
        };
        let max_depth = 1 + self.region_count;
        let current = depth
            .unwrap_or(1)
            .min(max_depth)
            .saturating_add_signed(step)
            .min(max_depth);
        if step != 0 || depth.is_some() {
            *depth = Some(current);
        }
        match current {
            0 => Some(bounds(display)),
            1 => Some(display.windows[window].rect),
            _ => ancestors(layers, self.leaf).nth(max_depth - current),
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
