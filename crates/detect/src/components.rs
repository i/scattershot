use crate::{
    bounds::Bounds,
    edges::{HORIZONTAL, VERTICAL},
};

struct Run {
    start: usize,
    end: usize,
    component: usize,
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

pub(crate) fn outlines(width: usize, edges: &[u8]) -> impl Iterator<Item = Outline> {
    let mut components = Vec::new();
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
        }
        std::mem::swap(&mut previous, &mut current);
        current.clear();
    }
    components
        .into_iter()
        .enumerate()
        .filter_map(|(index, component)| (component.root == index).then_some(component.outline))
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
