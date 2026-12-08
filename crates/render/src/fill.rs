use scattershot_core::Rect;
use tiny_skia::Pixmap;

use crate::pixels::{Screenshot, premultiplied_color, size};

const RING_COLOR_TOLERANCE: u8 = 8;

/// Reconstructs the background inside a whole-pixel rectangle from the ring
/// immediately outside it. Pixels off the image are not sampled.
pub fn background_patch(width: u32, height: u32, rgba: &[u8], source: Rect) -> Pixmap {
    let (width_in, height_in) = size(source);
    Background::sample_ring(Screenshot::new(width, height, rgba), source)
        .rasterize(width_in, height_in)
}

pub(crate) enum Background<'a> {
    Solid([u8; 4]),
    Gradient(Axis<'a>),
}

impl<'a> Background<'a> {
    pub fn sample_ring(image: Screenshot<'a>, source: Rect) -> Self {
        let x = source.min().x as u32;
        let y = source.min().y as u32;
        let (width, height) = size(source);
        let horizontal = Axis {
            image,
            horizontal: true,
            across: width,
            along: height,
            start: y,
            near: x.checked_sub(1),
            far: (x + width < image.width).then_some(x + width),
        };
        let vertical = Axis {
            image,
            horizontal: false,
            across: height,
            along: width,
            start: x,
            near: y.checked_sub(1),
            far: (y + height < image.height).then_some(y + height),
        };
        let mut ring = Ring::new();
        let horizontal_score = horizontal.measure(&mut ring);
        let vertical_score = vertical.measure(&mut ring);
        if ring.count == 0 {
            // When the selection covers the entire image there is no visible background.
            return Self::Solid([0; 4]);
        }
        // UI chrome can cover much of the ring; a majority close to the
        // median is still stronger evidence than individual edge samples.
        let median = ring.median();
        let matching = horizontal.count_near(median) + vertical.count_near(median);
        if matching > ring.count / 2 {
            return Self::Solid(median);
        }
        // Compare the average over each edge, not the sum: long edges should
        // not lose simply because they have more samples. Prefer two real edges
        // to extending a single edge when a layer touches the image border.
        if horizontal_score <= vertical_score {
            Self::Gradient(horizontal)
        } else {
            Self::Gradient(vertical)
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        match self {
            Self::Solid(color) => *color,
            Self::Gradient(axis) => {
                let (across, along) = if axis.horizontal { (x, y) } else { (y, x) };
                let (near, far) = axis.edges_at(along, axis.along);
                interpolate(near, far, axis.fraction(across, axis.across))
            }
        }
    }

    pub fn rasterize(&self, width: u32, height: u32) -> Pixmap {
        let mut pixmap = Pixmap::new(width, height).expect("a patch has a positive size");
        let pixels = pixmap.pixels_mut();
        match self {
            Self::Solid(color) => pixels.fill(premultiplied_color(*color)),
            Self::Gradient(axis) => {
                let (across, along) = if axis.horizontal {
                    (width, height)
                } else {
                    (height, width)
                };
                for offset in 0..along {
                    let (near, far) = axis.edges_at(offset, along);
                    let (start, stride) = if axis.horizontal {
                        (offset * width, 1)
                    } else {
                        (offset, width)
                    };
                    for step in 0..across {
                        let color = interpolate(near, far, axis.fraction(step, across));
                        pixels[(start + step * stride) as usize] = premultiplied_color(color);
                    }
                }
            }
        }
        pixmap
    }
}

pub(crate) struct Axis<'a> {
    image: Screenshot<'a>,
    horizontal: bool,
    across: u32,
    along: u32,
    start: u32,
    near: Option<u32>,
    far: Option<u32>,
}

impl Axis<'_> {
    fn sample(&self, across: u32, along: u32) -> [u8; 4] {
        if self.horizontal {
            self.image.pixel(across, self.start + along)
        } else {
            self.image.pixel(self.start + along, across)
        }
    }

    fn measure(&self, ring: &mut Ring) -> f64 {
        let mut difference = 0u64;
        for offset in 0..self.along {
            let near = self.near.map(|edge| self.sample(edge, offset));
            let far = self.far.map(|edge| self.sample(edge, offset));
            for color in near.into_iter().chain(far) {
                ring.record(color);
            }
            if let (Some(near), Some(far)) = (near, far) {
                difference += u64::from(color_distance(near, far));
            }
        }
        match (self.near, self.far) {
            (Some(_), Some(_)) => difference as f64 / f64::from(self.along),
            (Some(_), None) | (None, Some(_)) => f64::MAX,
            (None, None) => f64::INFINITY,
        }
    }

    fn count_near(&self, color: [u8; 4]) -> u64 {
        [self.near, self.far]
            .into_iter()
            .flatten()
            .flat_map(|edge| (0..self.along).map(move |offset| self.sample(edge, offset)))
            .filter(|sample| {
                sample
                    .iter()
                    .zip(color)
                    .all(|(sample, target)| sample.abs_diff(target) <= RING_COLOR_TOLERANCE)
            })
            .count() as u64
    }

    fn edges_at(&self, offset: u32, output_length: u32) -> ([u8; 4], [u8; 4]) {
        let sample = |edge| {
            if output_length == self.along {
                return self.sample(edge, offset);
            }
            let position = ((offset as f32 + 0.5) * self.along as f32 / output_length as f32 - 0.5)
                .clamp(0.0, (self.along - 1) as f32);
            let first = self.sample(edge, position as u32);
            let second = self.sample(edge, position.ceil() as u32);
            interpolate(first, second, position.fract())
        };
        let near = sample(
            self.near
                .or(self.far)
                .expect("the selected axis has an edge"),
        );
        let far = match (self.near, self.far) {
            (Some(_), Some(edge)) => sample(edge),
            _ => near,
        };
        (near, far)
    }

    fn fraction(&self, offset: u32, output_length: u32) -> f32 {
        let position = (offset as f32 + 0.5) * self.across as f32 / output_length as f32;
        // The outer samples sit half a pixel beyond the reconstructed rectangle.
        (position + 0.5) / (self.across as f32 + 1.0)
    }
}

struct Ring {
    histogram: [[u64; 256]; 4],
    count: u64,
}

impl Ring {
    fn new() -> Self {
        Self {
            histogram: [[0; 256]; 4],
            count: 0,
        }
    }

    fn record(&mut self, color: [u8; 4]) {
        for (histogram, channel) in self.histogram.iter_mut().zip(color) {
            histogram[usize::from(channel)] += 1;
        }
        self.count += 1;
    }

    fn median(&self) -> [u8; 4] {
        std::array::from_fn(|channel| {
            let mut cumulative = 0;
            self.histogram[channel]
                .iter()
                .position(|count| {
                    cumulative += count;
                    cumulative > self.count / 2
                })
                .expect("the sampled ring is nonempty") as u8
        })
    }
}

pub(crate) fn color_distance(first: [u8; 4], second: [u8; 4]) -> u32 {
    first
        .into_iter()
        .zip(second)
        .map(|(a, b)| u32::from(a.abs_diff(b)).pow(2))
        .sum()
}

fn interpolate(first: [u8; 4], second: [u8; 4], fraction: f32) -> [u8; 4] {
    std::array::from_fn(|channel| {
        let start = f32::from(first[channel]);
        (start + fraction * (f32::from(second[channel]) - start)).round() as u8
    })
}
