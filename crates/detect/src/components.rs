use std::ops::Range;

use crate::{
    bounds::Bounds,
    edges::{HORIZONTAL, VERTICAL},
};

struct Run {
    start: usize,
    end: usize,
    component: usize,
}

/// Consecutive edge pixels `start..end` on row `y`.
#[derive(Clone, Copy)]
pub(crate) struct Span {
    pub y: usize,
    pub start: usize,
    pub end: usize,
}

pub(crate) struct Outline {
    pub bounds: Bounds,
    pub edge_pixels: usize,
}

impl Outline {
    fn include(&mut self, other: &Self) {
        self.bounds.include(other.bounds);
        self.edge_pixels += other.edge_pixels;
    }
}

struct Component {
    root: usize,
    outline: Outline,
}

/// Every connected outline, with the spans of edge pixels it is made of.
pub(crate) struct Outlines {
    outlines: Vec<(Outline, Range<usize>)>,
    spans: Vec<Span>,
}

impl Outlines {
    /// Each outline with its spans, top row first.
    pub fn iter(&self) -> impl Iterator<Item = (&Outline, &[Span])> {
        self.outlines
            .iter()
            .map(|(outline, spans)| (outline, &self.spans[spans.clone()]))
    }
}

pub(crate) fn outlines(width: usize, edges: &[u8]) -> Outlines {
    let mut components = Vec::new();
    let mut spans = Vec::new();
    let mut previous = Vec::<Run>::new();
    let mut current = Vec::new();
    for (y, row) in edges.chunks_exact(width).enumerate() {
        let mut neighbors = previous.iter().peekable();
        let mut x = 0;
        while x < width {
            if row[x] == 0 {
                x += 1;
                continue;
            }
            let start = x;
            let mut outline = Outline {
                bounds: Bounds::EMPTY,
                edge_pixels: 0,
            };
            while x < width && row[x] != 0 {
                let edge = row[x];
                // The edge flags describe unit segments on the pixel grid. Their
                // endpoints bound the outline; texture bridges add no extent.
                if edge & (HORIZONTAL | VERTICAL) != 0 {
                    outline.edge_pixels += 1;
                    outline.bounds.include(Bounds {
                        left: x,
                        top: y,
                        right: x + usize::from(edge & HORIZONTAL != 0),
                        bottom: y + usize::from(edge & VERTICAL != 0),
                    });
                }
                x += 1;
            }
            while neighbors.peek().is_some_and(|run| run.end < start) {
                neighbors.next();
            }
            // Runs whose half-open endpoints touch are diagonally adjacent.
            let touching = neighbors.clone().take_while(|run| run.start <= x);
            let component = join(&mut components, touching, outline);
            current.push(Run {
                start,
                end: x,
                component,
            });
            spans.push((component, Span { y, start, end: x }));
        }
        std::mem::swap(&mut previous, &mut current);
        current.clear();
    }

    for (component, _) in &mut spans {
        *component = find_root(&mut components, *component);
    }
    // A stable sort keeps each outline's spans contiguous and top row first.
    spans.sort_by_key(|&(root, _)| root);
    let mut ranges = Vec::new();
    let mut start = 0;
    for group in spans.chunk_by(|a, b| a.0 == b.0) {
        ranges.push(start..start + group.len());
        start += group.len();
    }
    // Roots ascend in both lists, and every component holds at least one span.
    let outlines = components
        .into_iter()
        .enumerate()
        .filter(|(index, component)| component.root == *index)
        .map(|(_, component)| component.outline)
        .zip(ranges)
        .collect();
    Outlines {
        outlines,
        spans: spans.into_iter().map(|(_, span)| span).collect(),
    }
}

fn join<'a>(
    components: &mut Vec<Component>,
    touching: impl Iterator<Item = &'a Run>,
    mut outline: Outline,
) -> usize {
    let mut root = None;
    for run in touching {
        let neighbor = find_root(components, run.component);
        root = Some(match root {
            None => neighbor,
            Some(current) if current == neighbor => current,
            Some(current) => {
                let primary = current.min(neighbor);
                let merged = current.max(neighbor);
                outline.include(&components[merged].outline);
                components[merged].root = primary;
                primary
            }
        });
    }
    if let Some(root) = root {
        components[root].outline.include(&outline);
        root
    } else {
        let root = components.len();
        components.push(Component { root, outline });
        root
    }
}

fn find_root(components: &mut [Component], mut index: usize) -> usize {
    while components[index].root != index {
        let parent = components[index].root;
        let grandparent = components[parent].root;
        components[index].root = grandparent;
        index = grandparent;
    }
    index
}
