mod bounds;
mod components;
mod edges;
mod enclosure;
mod surfaces;

use std::cmp::Reverse;

use scattershot_core::{Layer, LayerId, LayerKind, Rect, WordSpan};

use bounds::Bounds;

const MIN_REGION_SIDE: usize = 6;

const MAX_LAYERS: usize = 400;

pub struct TextLine {
    pub rect: Rect,
    pub text: String,
    /// One per whitespace-separated word of `text`, or empty when unknown.
    pub words: Vec<WordSpan>,
}

/// Detects editable layers from straight, row-major RGBA (`width * height * 4` bytes).
/// Each source is on whole pixels, parents precede their children, and IDs index the result.
pub fn detect_layers(width: u32, height: u32, rgba: &[u8], text: &[TextLine]) -> Vec<Layer> {
    let (width, height) = (width as usize, height as usize);
    assert_eq!(rgba.len(), width * height * 4, "invalid RGBA dimensions");
    if width == 0 || height == 0 {
        return Vec::new();
    }

    let mut lines: Vec<_> = text
        .iter()
        .map(|line| (Bounds::from_rect(line.rect, width, height), line))
        .filter(|(bounds, _)| bounds.area() > 0)
        .collect();
    // OCR already identified a usable element, so budget for text before regions.
    lines.sort_by_key(|(bounds, _)| layer_order(*bounds));
    lines.truncate(MAX_LAYERS);

    let mut regions = Vec::new();
    if lines.len() < MAX_LAYERS {
        let image_area = width * height;
        let edges = edges::edge_map(width, height, rgba);
        let outlines = components::outlines(width, &edges);
        let outlines = outlines.iter().filter_map(|(outline, spans)| {
            let bounds = outline.bounds;
            let not_backdrop = bounds.area() <= image_area / 2;
            // Sparse connected edges are often wires or shadows, not a filled
            // region. Large candidates also need evidence on all four sides,
            // or, when round or slanted, an outline that walls off an inside.
            let has_body = not_backdrop && outline.edge_pixels * 8 >= bounds.area();
            (has_body
                || surfaces::is_closed(bounds, width, &edges)
                || not_backdrop && enclosure::encloses(spans))
            .then_some(bounds)
        });
        let fills = surfaces::surfaces(width, rgba);
        let borders = surfaces::bordered(width, rgba);
        let strips = surfaces::strips(width, fills.rules.into_iter().chain(borders.rules));
        let mut outlines: Vec<_> = outlines
            .chain(fills.panels)
            .chain(borders.panels)
            .chain(strips)
            .filter(|bounds| {
                bounds.width() >= MIN_REGION_SIDE
                    && bounds.height() >= MIN_REGION_SIDE
                    && bounds.area() < image_area - image_area / 10
            })
            .collect();
        outlines.sort_unstable_by_key(|bounds| layer_order(*bounds));
        for bounds in outlines {
            if lines.iter().any(|(line, _)| line.encloses_glyphs(bounds))
                || regions
                    .iter()
                    .any(|outer: &Bounds| outer.is_near_duplicate(bounds))
            {
                continue;
            }
            regions.push(bounds);
            if regions.len() + lines.len() == MAX_LAYERS {
                break;
            }
        }
    }

    let mut selected: Vec<_> = lines
        .into_iter()
        .map(|(bounds, line)| (bounds, Some(line)))
        .chain(regions.into_iter().map(|bounds| (bounds, None)))
        .collect();
    selected.sort_by_key(|(bounds, _)| layer_order(*bounds));
    selected
        .iter()
        .enumerate()
        .map(|(index, &(bounds, text))| {
            // The closest containing predecessor has the smallest enclosing area.
            let parent = selected[..index]
                .iter()
                .rposition(|(outer, _)| outer.area() > bounds.area() && outer.contains(bounds));
            Layer {
                id: LayerId(index as u32),
                source: bounds.to_rect(),
                kind: match text {
                    Some(line) => LayerKind::Text {
                        text: line.text.clone(),
                        words: line.words.clone(),
                    },
                    None => LayerKind::Region,
                },
                parent: parent.map(|index| LayerId(index as u32)),
            }
        })
        .collect()
}

fn layer_order(bounds: Bounds) -> (Reverse<usize>, usize, usize, usize, usize) {
    (
        Reverse(bounds.area()),
        bounds.top,
        bounds.left,
        bounds.bottom,
        bounds.right,
    )
}

#[cfg(test)]
mod tests;
