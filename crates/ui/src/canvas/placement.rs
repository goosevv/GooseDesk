use super::Point;

pub(super) const GAP: i32 = 12;

/// Integer world coordinates: x is the left edge, y the vertical centre.
#[derive(Clone, Copy)]
pub(super) struct Card {
    pub anchor: Point,
    pub width: i32,
    pub half_height: i32,
}

/// Inclusive forbidden anchor coordinates for the dragged card.
#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

impl Rect {
    fn contains(self, (x, y): Point) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }
}

/// A snapshot of the stationary cards and of the existing persisted-offset range.
/// No automatic placement happens on mount, and nothing but the dragged anchor changes.
pub(super) struct Placement {
    bounds: Rect,
    blocked: Vec<Rect>,
}

impl Placement {
    pub fn new(base: Point, offset_limit: i32, moving: Card, obstacles: Vec<Card>) -> Self {
        let mut placement = Self::group(
            offset_limit,
            &[(moving, (moving.anchor.0 - base.0, moving.anchor.1 - base.1))],
            &obstacles,
        );
        placement.bounds.left += moving.anchor.0;
        placement.bounds.right += moving.anchor.0;
        placement.bounds.top += moving.anchor.1;
        placement.bounds.bottom += moving.anchor.1;
        for r in &mut placement.blocked {
            r.left += moving.anchor.0;
            r.right += moving.anchor.0;
            r.top += moving.anchor.1;
            r.bottom += moving.anchor.1;
        }
        placement
    }

    /// Find one common translation. Every member keeps its relative position,
    /// and stationary cards (including disconnected ones) never move.
    pub fn group(limit: i32, moving: &[(Card, Point)], obstacles: &[Card]) -> Self {
        let mut bounds = Rect {
            left: -2 * limit,
            right: 2 * limit,
            top: -2 * limit,
            bottom: 2 * limit,
        };
        let mut envelope = Rect {
            left: i32::MAX,
            right: i32::MIN,
            top: i32::MAX,
            bottom: i32::MIN,
        };
        for &(card, offset) in moving {
            bounds.left = bounds.left.max(-limit - offset.0);
            bounds.right = bounds.right.min(limit - offset.0);
            bounds.top = bounds.top.max(-limit - offset.1);
            bounds.bottom = bounds.bottom.min(limit - offset.1);
            let (x, y) = card.anchor;
            envelope.left = envelope.left.min(x);
            envelope.right = envelope.right.max(x + card.width);
            envelope.top = envelope.top.min(y - card.half_height);
            envelope.bottom = envelope.bottom.max(y + card.half_height);
        }
        let mut blocked = Vec::new();
        let mut add = |rect: Rect| {
            for card in obstacles {
                let (x, y) = card.anchor;
                let forbid = Rect {
                    left: (x - rect.right - GAP + 1).max(bounds.left),
                    right: (x + card.width - rect.left + GAP - 1).min(bounds.right),
                    top: (y - card.half_height - rect.bottom - GAP + 1).max(bounds.top),
                    bottom: (y + card.half_height - rect.top + GAP - 1).min(bounds.bottom),
                };
                if forbid.left <= forbid.right && forbid.top <= forbid.bottom {
                    blocked.push(forbid);
                }
            }
        };
        if moving.len().saturating_mul(obstacles.len()) > 8192 {
            // Avoid quadratic pair tables for enormous selections. A
            // conservative box may snap farther but can never overlap cards.
            add(envelope);
        } else {
            for &(card, _) in moving {
                let (x, y) = card.anchor;
                add(Rect {
                    left: x,
                    right: x + card.width,
                    top: y - card.half_height,
                    bottom: y + card.half_height,
                });
            }
        }
        Self { bounds, blocked }
    }

    pub fn nearest(&self, wanted: Point) -> Option<Point> {
        let b = self.bounds;
        let wanted = (
            wanted.0.clamp(b.left, b.right),
            wanted.1.clamp(b.top, b.bottom),
        );
        if !self.blocked.iter().any(|r| r.contains(wanted)) {
            return Some(wanted);
        }

        // For every x slab where obstacles are constant, choose the x closest to the
        // pointer and test the closest available y on either side. Sweep events plus
        // a compressed interval tree avoid a per-column/pixel scan of dense layouts.
        let ends = self.blocked.iter().flat_map(|r| [r.top, r.bottom + 1]);
        let mut borders: Vec<_> = [b.top, b.bottom + 1].into_iter().chain(ends).collect();
        borders.sort_unstable();
        borders.dedup();
        let mut rows = RowCoverage::new(&borders);
        let mut events = Vec::with_capacity(2 * self.blocked.len() + 1);
        for r in &self.blocked {
            let top = borders.binary_search(&r.top).unwrap();
            let end = borders.binary_search(&(r.bottom + 1)).unwrap();
            events.push((r.left, top, end, 1));
            events.push((r.right + 1, top, end, -1));
        }
        events.push((b.right + 1, 0, 0, 0)); // evaluates the space outside the group, too
        events.sort_unstable();

        let mut left = b.left;
        let mut best = None;
        for (at, lo, hi, delta) in events {
            if at > left {
                let x = wanted.0.clamp(left, at - 1);
                let dx = i64::from(x - wanted.0);
                let dx2 = dx * dx;
                if best.is_none_or(|(dist, _, _)| dx2 <= dist) {
                    for below in [true, false] {
                        if let Some(y) = rows.nearest(wanted.1, below) {
                            let dy = i64::from(y - wanted.1);
                            let key = (dx2 + dy * dy, y, x);
                            if best.is_none_or(|current| key < current) {
                                best = Some(key);
                            }
                        }
                    }
                }
            }
            if delta != 0 {
                rows.add(lo, hi, delta);
            }
            left = at;
        }
        best.map(|(_, y, x)| (x, y))
    }
}

/// The leaves are half-open intervals of integer world rows, not individual pixels.
struct RowCoverage<'a> {
    ends: &'a [i32],
    count: Vec<i32>,
    full: Vec<bool>,
}

impl<'a> RowCoverage<'a> {
    fn new(ends: &'a [i32]) -> Self {
        let slots = ends.len() * 4;
        Self {
            ends,
            count: vec![0; slots],
            full: vec![false; slots],
        }
    }

    fn add(&mut self, from: usize, to: usize, delta: i32) {
        self.add_range(1, 0, self.ends.len() - 1, from..to, delta);
    }

    fn add_range(
        &mut self,
        i: usize,
        l: usize,
        r: usize,
        range: std::ops::Range<usize>,
        delta: i32,
    ) {
        if r <= range.start || range.end <= l {
            return;
        }
        let split = r - l > 1;
        if range.start <= l && r <= range.end {
            self.count[i] += delta;
        } else {
            let m = (l + r) / 2;
            self.add_range(i * 2, l, m, range.clone(), delta);
            self.add_range(i * 2 + 1, m, r, range, delta);
        }
        self.full[i] = self.count[i] > 0 || (split && self.full[i * 2] && self.full[i * 2 + 1]);
    }

    fn nearest(&self, y: i32, below: bool) -> Option<i32> {
        self.find(1, 0, self.ends.len() - 1, y, below)
    }

    fn find(&self, i: usize, l: usize, r: usize, y: i32, below: bool) -> Option<i32> {
        if self.full[i] || (below && self.ends[l] > y) || (!below && self.ends[r] <= y) {
            return None;
        }
        if r - l == 1 {
            return Some(y.clamp(self.ends[l], self.ends[r] - 1));
        }
        let m = (l + r) / 2;
        if below {
            self.find(i * 2 + 1, m, r, y, below)
                .or_else(|| self.find(i * 2, l, m, y, below))
        } else {
            self.find(i * 2, l, m, y, below)
                .or_else(|| self.find(i * 2 + 1, m, r, y, below))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(anchor: Point, width: i32, half_height: i32) -> Card {
        Card {
            anchor,
            width,
            half_height,
        }
    }

    #[test]
    fn group_keeps_shape_and_intersects_every_members_offset_bounds() {
        let moving = [
            (card((0, 0), 40, 10), (90, 0)),
            (card((0, 100), 40, 10), (-20, 0)),
        ];
        let p = Placement::group(100, &moving, &[card((135, 110), 50, 14)]);
        assert_eq!(p.nearest((27, 0)), Some((10, 0)));
        assert_eq!(p.nearest((-100, 0)), Some((-80, 0)));
        let p = Placement::group(400, &moving, &[card((135, 110), 50, 14)]);
        assert_eq!(p.nearest((100, 0)), Some((83, 0)));
        // Gap between the group's two cards rather than blocking its full bounding box.
        assert_eq!(
            Placement::group(400, &moving, &[card((100, 50), 60, 10)]).nearest((100, 0)),
            Some((100, 0))
        );
    }

    #[test]
    fn preserves_free_drag_and_resolves_partial_and_full_overlap_with_real_extents() {
        let p = Placement::new(
            (0, 0),
            400,
            card((0, 0), 115, 14),
            vec![card((60, 70), 235, 40)],
        );
        assert_eq!(p.nearest((45, 3)), Some((45, 3)));
        assert_eq!(p.nearest((45, 8)), Some((45, 4)));
        assert_eq!(p.nearest((60, 70)), Some((60, 4)));
        assert_eq!(p.nearest((300, 70)), Some((307, 70)));
        assert_eq!(p.nearest((307, 70)), Some((307, 70)));
        assert_eq!(
            Placement::new((0, 0), 50, card((0, 0), 115, 14), vec![]).nearest((8, -12)),
            Some((8, -12))
        );
    }

    #[test]
    fn jumps_past_a_dense_group_instead_of_entering_the_next_card() {
        let obstacles = (0..4)
            .flat_map(|i| (0..9).map(move |j| card((i * 205, (j - 4) * 70), 196, 32)))
            .collect();
        let p = Placement::new((205, 0), 1000, card((205, 0), 235, 32), obstacles);
        assert_eq!(p.nearest((205, 0)), Some((205, -356)));
        let dense = vec![card((0, 0), 200, 60)];
        assert_eq!(
            Placement::new((0, 0), 30, card((0, 0), 90, 70), dense).nearest((0, 0)),
            None
        );
    }

    #[test]
    fn matches_an_exhaustive_search_including_world_bounds_and_overlapping_legacy_cards() {
        let mut seed = 0x42_e13_u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed % n) as i32
        };
        for _ in 0..60 {
            let obstacles: Vec<_> = (0..10)
                .map(|_| card((next(100) - 50, next(100) - 50), next(25) + 1, next(15) + 1))
                .collect();
            let p = Placement::new((0, 0), 34, card((0, 0), 20, 10), obstacles.clone());
            for _ in 0..5 {
                let (x, y) = (next(69) - 34, next(69) - 34);
                let expected = (-34..=34)
                    .flat_map(|sy| (-34..=34).map(move |sx| (sx, sy)))
                    .filter(|&(sx, sy)| {
                        obstacles.iter().all(|o| {
                            sx + 20 + GAP <= o.anchor.0
                                || o.anchor.0 + o.width + GAP <= sx
                                || (sy - o.anchor.1).abs() >= 10 + o.half_height + GAP
                        })
                    })
                    .map(|(sx, sy)| ((sx - x).pow(2) + (sy - y).pow(2), sy, sx))
                    .min()
                    .map(|(_, sy, sx)| (sx, sy));
                assert_eq!(p.nearest((x, y)), expected);
            }
        }
    }
}
