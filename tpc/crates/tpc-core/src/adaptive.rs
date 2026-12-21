//! Adaptive clearing (spec 5.7, D-95): the tool-centre path for a pocket that keeps the radial
//! engagement near one value, so the cutter never takes a full-width bite after the entry.
//!
//! The pocket is rasterised. A distance field grows from the entry point, and each ring is the
//! contour of that field one engagement further out, so every ring cuts a strip of about the
//! optimal width. A ring stops where it meets the walls. The exact wall and island loops are cut
//! last by the caller, so the finished wall is exact whatever the raster resolution.
//!
//! Everything here is deterministic: scan order, no randomness, no hashing of floats.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use tpc_geom::offset::Footprint;

/// The most cells the raster may have. Past this the cell grows, and the rings lose accuracy.
pub(crate) const MAX_CELLS: f64 = 2.5e6;
/// The smallest cell, in mm.
pub(crate) const MIN_CELL: f64 = 0.01;
/// Cells to a ring's spacing, at least. Fewer and the ring spacing wobbles.
const CELLS_PER_ENGAGEMENT: f64 = 6.0;
/// The rings stay this far from the wall, as a fraction of the engagement, so the exact wall
/// loop takes a strip of about one and a half engagements.
const WALL_GAP: f64 = 0.5;

/// What the caller gives the engine.
pub struct Input<'a> {
    /// The tool-centre region: a point is allowed if it is inside any of these.
    pub outer: &'a [Footprint],
    /// Tool-centre regions that are not allowed: the islands grown by the tool radius and the stock allowance.
    pub holes: &'a [Footprint],
    /// Whether the outer boundary is a wall. An open outline has none: the stock edge is not a wall.
    pub erode_outer: bool,
    pub tool_r: f64,
    /// The optimal radial engagement, in mm.
    pub engagement: f64,
    /// The helix path radius, in mm. The helix cuts a hole of this plus the tool radius.
    pub helix_r: f64,
    pub climb: bool,
}

/// How a chain gets the tool down to cut depth.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// A helical ramp round `centre` at `radius`, starting at `angle` (radians), ending at the same
    /// angle on the circle, then the chain's first point.
    Helix { centre: [f64; 2], radius: f64, angle: f64 },
    /// A straight plunge at a point where the tool is in air, then a feed to the chain's first point.
    Plunge { at: [f64; 2] },
}

/// One run of cutting at depth: an entry, then a polyline at feed.
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub entry: Entry,
    pub pts: Vec<[f64; 2]>,
}

pub(crate) struct Grid {
    pub x0: f64,
    pub y0: f64,
    pub h: f64,
    pub nx: usize,
    pub ny: usize,
}

impl Grid {
    pub(crate) fn idx(&self, i: usize, j: usize) -> usize {
        j * self.nx + i
    }
    pub(crate) fn centre(&self, i: usize, j: usize) -> [f64; 2] {
        [self.x0 + i as f64 * self.h, self.y0 + j as f64 * self.h]
    }
    pub(crate) fn cell_of(&self, p: [f64; 2]) -> (usize, usize) {
        let i = ((p[0] - self.x0) / self.h).round().clamp(0.0, (self.nx - 1) as f64) as usize;
        let j = ((p[1] - self.y0) / self.h).round().clamp(0.0, (self.ny - 1) as f64) as usize;
        (i, j)
    }
}

/// A float that orders, for the heap. Distances are never NaN.
#[derive(Clone, Copy, PartialEq)]
struct Key(f64);
impl Eq for Key {}
impl PartialOrd for Key {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Key {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.partial_cmp(&o.0).unwrap_or(std::cmp::Ordering::Equal)
    }
}

/// The first-order upwind solution of one cell from its best neighbour on each axis.
fn upwind(a: f64, b: f64, h: f64) -> f64 {
    match (a.is_finite(), b.is_finite()) {
        (false, false) => f64::INFINITY,
        (true, false) => a + h,
        (false, true) => b + h,
        (true, true) => {
            if (a - b).abs() >= h {
                a.min(b) + h
            } else {
                (a + b + (2.0 * h * h - (a - b) * (a - b)).sqrt()) / 2.0
            }
        }
    }
}

/// Distance from `sources` through the `domain` cells (the fast marching method). A cell the
/// front cannot reach is infinite. A source is distance 0 whether or not it is in the domain.
pub(crate) fn fmm(g: &Grid, domain: &[bool], sources: &[usize]) -> Vec<f64> {
    let mut d = vec![f64::INFINITY; g.nx * g.ny];
    let mut done = vec![false; g.nx * g.ny];
    let mut heap = BinaryHeap::new();
    for &s in sources {
        if d[s] != 0.0 {
            d[s] = 0.0;
            heap.push((Reverse(Key(0.0)), s));
        }
    }
    while let Some((Reverse(Key(_)), c)) = heap.pop() {
        if done[c] {
            continue;
        }
        done[c] = true;
        let (i, j) = (c % g.nx, c / g.nx);
        let mut nb = [None; 4];
        if i > 0 {
            nb[0] = Some(c - 1);
        }
        if i + 1 < g.nx {
            nb[1] = Some(c + 1);
        }
        if j > 0 {
            nb[2] = Some(c - g.nx);
        }
        if j + 1 < g.ny {
            nb[3] = Some(c + g.nx);
        }
        for n in nb.into_iter().flatten() {
            if done[n] || !domain[n] {
                continue;
            }
            let (ni, nj) = (n % g.nx, n / g.nx);
            let val = |k: Option<usize>| k.filter(|&k| done[k]).map_or(f64::INFINITY, |k| d[k]);
            let a = val(if ni > 0 { Some(n - 1) } else { None }).min(val(if ni + 1 < g.nx { Some(n + 1) } else { None }));
            let b = val(if nj > 0 { Some(n - g.nx) } else { None }).min(val(if nj + 1 < g.ny { Some(n + g.nx) } else { None }));
            let t = upwind(a, b, g.h);
            if t < d[n] {
                d[n] = t;
                heap.push((Reverse(Key(t)), n));
            }
        }
    }
    d
}

/// Walk downhill from `from` on a distance field until its value is at most `stop`: from cell to
/// the lowest of its eight neighbours. Returns the walk, `from` first. Down the field is toward the
/// sources, so the walk ends in cleared ground.
pub(crate) fn descend(g: &Grid, d: &[f64], from: [f64; 2], stop: f64) -> Vec<[f64; 2]> {
    let mut path = vec![from];
    let (mut i, mut j) = g.cell_of(from);
    let mut v = d[g.idx(i, j)];
    while v.is_finite() && v > stop {
        let mut best: Option<(usize, usize, f64)> = None;
        for dj in -1i64..=1 {
            for di in -1i64..=1 {
                if di == 0 && dj == 0 {
                    continue;
                }
                let (ni, nj) = (i as i64 + di, j as i64 + dj);
                if ni < 0 || nj < 0 || ni >= g.nx as i64 || nj >= g.ny as i64 {
                    continue;
                }
                let nv = d[g.idx(ni as usize, nj as usize)];
                if nv < best.map_or(v, |b| b.2) {
                    best = Some((ni as usize, nj as usize, nv));
                }
            }
        }
        let Some((ni, nj, nv)) = best else { break };
        (i, j, v) = (ni, nj, nv);
        path.push(g.centre(i, j));
    }
    path
}

/// Douglas-Peucker on an open polyline, keeping the ends. `tol` is in mm.
pub(crate) fn simplify(pts: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (pa, pb) = (pts[a], pts[b]);
        let ab = [pb[0] - pa[0], pb[1] - pa[1]];
        let len2 = ab[0] * ab[0] + ab[1] * ab[1];
        let mut worst = (0.0, 0usize);
        for (k, p) in pts.iter().enumerate().take(b).skip(a + 1) {
            let t = if len2 < 1e-18 { 0.0 } else { (((p[0] - pa[0]) * ab[0] + (p[1] - pa[1]) * ab[1]) / len2).clamp(0.0, 1.0) };
            let q = [pa[0] + t * ab[0] - p[0], pa[1] + t * ab[1] - p[1]];
            let dist = q[0].hypot(q[1]);
            if dist > worst.0 {
                worst = (dist, k);
            }
        }
        if worst.0 > tol {
            keep[worst.1] = true;
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    pts.iter().zip(&keep).filter(|(_, &k)| k).map(|(p, _)| *p).collect()
}

/// Smooth a polyline's grid wobble: two passes of 1-2-1 on the interior points, ends fixed. A
/// closed ring is smoothed round its seam.
pub(crate) fn smooth(pts: &mut [[f64; 2]], closed: bool) {
    let n = pts.len();
    if n < 4 {
        return;
    }
    for _ in 0..2 {
        let old = pts.to_vec();
        let (lo, hi) = if closed { (0, n - 1) } else { (1, n - 2) };
        for i in lo..=hi {
            let (p, q) = if closed {
                (old[(i + n - 2) % (n - 1)], old[(i + 1) % (n - 1)])
            } else {
                (old[i - 1], old[i + 1])
            };
            for k in 0..2 {
                pts[i][k] = 0.25 * p[k] + 0.5 * old[i][k] + 0.25 * q[k];
            }
        }
        if closed {
            pts[n - 1] = pts[0];
        }
    }
}

/// One oriented contour segment of a cell: from one grid edge to another.
struct Seg {
    from: u64,
    to: u64,
    a: [f64; 2],
    b: [f64; 2],
}

/// The contour of `d` at `level` in the given cells, each as a polyline. The cleared side (below
/// the level) is on the right of travel, so the uncut side is on the left (climb). A ring that
/// closes repeats its first point as its last.
pub(crate) fn contour(g: &Grid, d: &[f64], level: f64, cells: &[u32]) -> Vec<Vec<[f64; 2]>> {
    let mut segs: Vec<Seg> = Vec::new();
    for &c in cells {
        let (i, j) = (c as usize % g.nx, c as usize / g.nx);
        // Corners counter-clockwise from the bottom left.
        let corner = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
        let val: Vec<f64> = corner.iter().map(|&(a, b)| d[g.idx(a, b)]).collect();
        let pt: Vec<[f64; 2]> = corner.iter().map(|&(a, b)| g.centre(a, b)).collect();
        let inside: Vec<bool> = val.iter().map(|&v| v < level).collect();
        let key = |e: usize| -> u64 {
            let base = |a: usize, b: usize| 2 * (b * g.nx + a) as u64;
            match e {
                0 => base(i, j),
                1 => base(i + 1, j) + 1,
                2 => base(i, j + 1),
                _ => base(i, j) + 1,
            }
        };
        // Crossings in counter-clockwise order along the cell's boundary: (leaves the cleared side?, key, point).
        let mut cross: Vec<(bool, u64, [f64; 2])> = Vec::new();
        for e in 0..4 {
            let (a, b) = (e, (e + 1) % 4);
            if inside[a] != inside[b] {
                let t = (level - val[a]) / (val[b] - val[a]);
                let p = [pt[a][0] + (pt[b][0] - pt[a][0]) * t, pt[a][1] + (pt[b][1] - pt[a][1]) * t];
                cross.push((inside[a], key(e), p));
            }
        }
        let n = cross.len();
        for k in 0..n {
            // A segment starts where the boundary enters the cleared side and ends at the next exit.
            if !cross[k].0 {
                let next = cross[(k + 1) % n];
                segs.push(Seg { from: cross[k].1, to: next.1, a: cross[k].2, b: next.2 });
            }
        }
    }
    // Join the segments end to start.
    let by_from: HashMap<u64, usize> = segs.iter().enumerate().map(|(i, s)| (s.from, i)).collect();
    let is_to: std::collections::HashSet<u64> = segs.iter().map(|s| s.to).collect();
    let mut used = vec![false; segs.len()];
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let walk = |start: usize, used: &mut Vec<bool>| -> Vec<[f64; 2]> {
        let mut line = vec![segs[start].a];
        let mut cur = start;
        loop {
            used[cur] = true;
            line.push(segs[cur].b);
            match by_from.get(&segs[cur].to) {
                Some(&nx) if !used[nx] => cur = nx,
                _ => break,
            }
        }
        line
    };
    for s in 0..segs.len() {
        if !used[s] && !is_to.contains(&segs[s].from) {
            out.push(walk(s, &mut used));
        }
    }
    for s in 0..segs.len() {
        if !used[s] {
            let mut line = walk(s, &mut used);
            // A closed ring ends where it began; close it exactly.
            let first = line[0];
            *line.last_mut().unwrap() = first;
            out.push(line);
        }
    }
    out
}

/// The engine's result: the chains, and what the caller needs to enter the wall loops.
pub struct Clear {
    pub chains: Vec<Chain>,
    grid: Grid,
    /// Distance from the ground the rings and entries have cleared, through the tool-centre region.
    to_cleared: Vec<f64>,
}

impl Clear {
    /// A result with nothing to cut.
    pub(crate) fn empty() -> Clear {
        Clear { chains: Vec::new(), grid: Grid { x0: 0.0, y0: 0.0, h: 1.0, nx: 2, ny: 2 }, to_cleared: vec![f64::INFINITY; 4] }
    }

    /// For a wall loop with these candidate start points, the one nearest cleared ground, and the
    /// path from the cleared ground to it: the plunge point first, the candidate last.
    pub fn wall_entry(&self, cand: &[[f64; 2]]) -> Option<(usize, Vec<[f64; 2]>)> {
        let g = &self.grid;
        // A vertex on the wall is not in the tool-centre cells, so measure from the nearest cell that is.
        let near = |p: [f64; 2]| -> Option<([f64; 2], f64)> {
            let (ci, cj) = g.cell_of(p);
            let mut best: Option<([f64; 2], f64, f64)> = None;
            for dj in -2i64..=2 {
                for di in -2i64..=2 {
                    let (i, j) = (ci as i64 + di, cj as i64 + dj);
                    if i < 0 || j < 0 || i >= g.nx as i64 || j >= g.ny as i64 {
                        continue;
                    }
                    let v = self.to_cleared[g.idx(i as usize, j as usize)];
                    let c = g.centre(i as usize, j as usize);
                    let dist = (c[0] - p[0]).hypot(c[1] - p[1]);
                    if v.is_finite() && best.is_none_or(|b| dist < b.2) {
                        best = Some((c, v, dist));
                    }
                }
            }
            best.map(|b| (b.0, b.1 + b.2))
        };
        let mut pick: Option<(usize, [f64; 2], f64)> = None;
        for (i, &p) in cand.iter().enumerate() {
            if let Some((c, v)) = near(p) {
                if pick.is_none_or(|b| v < b.2) {
                    pick = Some((i, c, v));
                }
            }
        }
        let (best, start, _) = pick?;
        let mut walk = descend(g, &self.to_cleared, start, g.h * 0.5);
        walk.reverse();
        walk.push(cand[best]);
        Some((best, simplify(&walk, g.h * 0.25)))
    }
}

/// The raster of a region: the cells where the tool centre may be, and the distances to the walls.
pub(crate) struct Raster {
    pub g: Grid,
    pub allowed: Vec<bool>,
    /// Distance to the nearest wall of any kind, through the allowed cells.
    pub to_wall: Vec<f64>,
    /// Distance to the nearest true wall (an island, or the outer wall when it is one).
    pub to_gap: Vec<f64>,
}

/// Rasterise the region with cell size `h`, over the box `lo`..`hi`.
pub(crate) fn raster(inp: &Input, lo: [f64; 2], hi: [f64; 2], h: f64) -> Raster {
    let pad = 2.0 * h;
    let nx = ((hi[0] - lo[0] + 2.0 * pad) / h).ceil() as usize + 1;
    let ny = ((hi[1] - lo[1] + 2.0 * pad) / h).ceil() as usize + 1;
    let g = Grid { x0: lo[0] - pad, y0: lo[1] - pad, h, nx, ny };
    let cells = nx * ny;

    // The masks: allowed tool-centre cells, and the cells that are walls for the rings' gap.
    let bounds: Vec<([f64; 2], [f64; 2])> = inp.outer.iter().chain(inp.holes).map(|f| f.bounds()).collect();
    let n_outer = inp.outer.len();
    let mut allowed = vec![false; cells];
    let mut gap_wall = vec![false; cells];
    for j in 0..ny {
        for i in 0..nx {
            let p = g.centre(i, j);
            let hit = |k: usize, f: &Footprint| {
                let (l, u) = bounds[k];
                p[0] >= l[0] && p[0] <= u[0] && p[1] >= l[1] && p[1] <= u[1] && f.contains(p)
            };
            let in_outer = inp.outer.iter().enumerate().any(|(k, f)| hit(k, f));
            let in_hole = inp.holes.iter().enumerate().any(|(k, f)| hit(n_outer + k, f));
            let c = g.idx(i, j);
            allowed[c] = in_outer && !in_hole;
            gap_wall[c] = in_hole || (inp.erode_outer && !in_outer);
        }
    }
    let sources_all: Vec<usize> = (0..cells).filter(|&c| !allowed[c]).collect();
    let sources_gap: Vec<usize> = (0..cells).filter(|&c| gap_wall[c]).collect();
    // Distance to the nearest wall of any kind (for the entry) and to the nearest true wall (for the gap).
    let to_wall = fmm(&g, &allowed, &sources_all);
    let to_gap = if sources_gap.is_empty() { vec![f64::INFINITY; cells] } else { fmm(&g, &allowed, &sources_gap) };
    Raster { g, allowed, to_wall, to_gap }
}

impl Raster {
    /// How a seed cell is entered: a helix when it fits, else a plunge. The point is where the helix ends.
    pub(crate) fn entry_for(&self, inp: &Input, seed_cell: usize, toward: Option<[f64; 2]>) -> (Entry, [f64; 2]) {
        let g = &self.g;
        let at = g.centre(seed_cell % g.nx, seed_cell / g.nx);
        if inp.helix_r > 0.0 && self.to_wall[seed_cell] - g.h >= inp.helix_r {
            let angle = toward.map_or(0.0, |t| (t[1] - at[1]).atan2(t[0] - at[0]));
            (Entry::Helix { centre: at, radius: inp.helix_r, angle }, [at[0] + inp.helix_r * angle.cos(), at[1] + inp.helix_r * angle.sin()])
        } else {
            (Entry::Plunge { at }, at)
        }
    }

    /// Mark the ground an entry clears: the helix's disc, or the plunge point.
    pub(crate) fn mark_seed(&self, cleared: &mut [bool], seed_cell: usize, entry: &Entry) {
        let g = &self.g;
        let at = g.centre(seed_cell % g.nx, seed_cell / g.nx);
        let reach = match entry {
            Entry::Helix { radius, .. } => *radius,
            Entry::Plunge { .. } => 0.0,
        };
        let n = (reach / g.h).ceil() as i64 + 1;
        let (ci, cj) = g.cell_of(at);
        for dj in -n..=n {
            for di in -n..=n {
                let (i, j) = (ci as i64 + di, cj as i64 + dj);
                if i < 0 || j < 0 || i >= g.nx as i64 || j >= g.ny as i64 {
                    continue;
                }
                let c = g.idx(i as usize, j as usize);
                let p = g.centre(i as usize, j as usize);
                if self.allowed[c] && (p[0] - at[0]).hypot(p[1] - at[1]) <= reach + g.h * 0.5 {
                    cleared[c] = true;
                }
            }
        }
    }
}

/// Plan the ring chains for a region (spec 5.7).
pub fn clear(inp: &Input) -> Result<Clear, String> {
    if inp.outer.is_empty() {
        return Ok(Clear {
            chains: Vec::new(),
            grid: Grid { x0: 0.0, y0: 0.0, h: 1.0, nx: 2, ny: 2 },
            to_cleared: vec![f64::INFINITY; 4],
        });
    }
    let ae = inp.engagement;
    if ae.is_nan() || ae <= 0.0 || inp.tool_r.is_nan() || inp.tool_r <= 0.0 {
        return Err("adaptive clearing needs a positive engagement and tool radius".into());
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for f in inp.outer {
        let (l, h) = f.bounds();
        for k in 0..2 {
            lo[k] = lo[k].min(l[k]);
            hi[k] = hi[k].max(h[k]);
        }
    }
    let area = ((hi[0] - lo[0]) * (hi[1] - lo[1])).max(1e-6);
    let h = (ae / CELLS_PER_ENGAGEMENT).max((area / MAX_CELLS).sqrt()).max(MIN_CELL);
    let ras = raster(inp, lo, hi, h);
    let (g, allowed, to_wall, to_gap) = (&ras.g, &ras.allowed, &ras.to_wall, &ras.to_gap);
    let (nx, ny) = (g.nx, g.ny);
    let cells = nx * ny;
    let gap = WALL_GAP * ae;
    // The ring domain: allowed, and the gap from the walls. Half a cell of the distance is the
    // cell centre's own offset from the wall's cell centre.
    let ring_ok: Vec<bool> = (0..cells).map(|c| allowed[c] && to_gap[c] - g.h * 0.5 >= gap).collect();

    // Label the connected regions of the ring domain, largest first.
    let mut label = vec![u32::MAX; cells];
    let mut regions: Vec<Vec<usize>> = Vec::new();
    for c in 0..cells {
        if !ring_ok[c] || label[c] != u32::MAX {
            continue;
        }
        let id = regions.len() as u32;
        let mut members = Vec::new();
        let mut stack = vec![c];
        label[c] = id;
        while let Some(x) = stack.pop() {
            members.push(x);
            let (i, j) = (x % nx, x / nx);
            let mut push = |y: usize| {
                if ring_ok[y] && label[y] == u32::MAX {
                    label[y] = id;
                    stack.push(y);
                }
            };
            if i > 0 { push(x - 1); }
            if i + 1 < nx { push(x + 1); }
            if j > 0 { push(x - nx); }
            if j + 1 < ny { push(x + nx); }
        }
        members.sort_unstable();
        regions.push(members);
    }
    let min_cells = ((ae / h).powi(2)).ceil() as usize;
    let mut order: Vec<usize> = (0..regions.len()).filter(|&r| regions[r].len() >= min_cells).collect();
    order.sort_by(|&a, &b| regions[b].len().cmp(&regions[a].len()).then(regions[a][0].cmp(&regions[b][0])));

    let mut chains: Vec<Chain> = Vec::new();
    let mut cleared = vec![false; cells];
    let entry_for = |seed_cell: usize, toward: Option<[f64; 2]>| ras.entry_for(inp, seed_cell, toward);
    let mark_seed = |cleared: &mut Vec<bool>, seed_cell: usize, entry: &Entry| ras.mark_seed(cleared, seed_cell, entry);

    for &r in &order {
        let members = &regions[r];
        // The seed: the roomiest cell of the region, the first in scan order on a tie.
        let seed = members.iter().copied().fold(members[0], |best, c| if to_wall[c] > to_wall[best] + 1e-9 { c } else { best });
        let mut domain = vec![false; cells];
        for &c in members {
            domain[c] = true;
        }
        let d = fmm(g, &domain, &[seed]);
        let dmax = members.iter().map(|&c| d[c]).filter(|v| v.is_finite()).fold(0.0, f64::max);
        let seed_at = g.centre(seed % nx, seed / nx);
        let (entry, _) = entry_for(seed, None);
        let rho = match entry {
            Entry::Helix { radius, .. } => radius,
            Entry::Plunge { .. } => 0.0,
        };
        // Level k is the contour at rho + k * engagement; the cells it passes through, by level.
        let level_of = |k: usize| rho + k as f64 * ae;
        let n_levels = if dmax > level_of(1) { ((dmax - rho) / ae).floor() as usize } else { 0 };
        let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); n_levels + 1];
        for &c in members {
            let (i, j) = (c % nx, c / nx);
            if i + 1 >= nx || j + 1 >= ny {
                continue;
            }
            let v = [d[c], d[c + 1], d[c + nx], d[c + nx + 1]];
            if v.iter().any(|x| !x.is_finite()) || !(domain[c + 1] && domain[c + nx] && domain[c + nx + 1]) {
                continue;
            }
            let (vlo, vhi) = (v.iter().cloned().fold(f64::INFINITY, f64::min), v.iter().cloned().fold(0.0, f64::max));
            let mut k = (((vlo - rho) / ae).floor() as i64).max(1) as usize;
            while k <= n_levels && level_of(k) <= vhi {
                if level_of(k) > vlo {
                    buckets[k].push(c as u32);
                }
                k += 1;
            }
        }
        // The first chain, seeded at the entry.
        let mut prev_end = seed_at;
        let mut first = true;
        mark_seed(&mut cleared, seed, &entry);
        let mut any_ring = false;
        let tol = (h * 0.25).max(0.005);
        for (k, bucket) in buckets.iter().enumerate().skip(1) {
            let mut lines = contour(g, &d, level_of(k), bucket);
            for line in lines.iter_mut() {
                let closed = line.len() > 2 && line[0] == line[line.len() - 1];
                smooth(line, closed);
                let mut s = simplify(line, tol);
                if !inp.climb {
                    s.reverse();
                }
                *line = s;
            }
            lines.retain(|l| l.len() >= 2);
            // Nearest chain first, from where the last one ended.
            let mut left = lines;
            while !left.is_empty() {
                let (ix, _) = left.iter().enumerate().fold((0, f64::INFINITY), |best, (i, l)| {
                    let dd = (l[0][0] - prev_end[0]).hypot(l[0][1] - prev_end[1]);
                    if dd < best.1 - 1e-9 { (i, dd) } else { best }
                });
                let mut pts = left.remove(ix);
                let ent = if first {
                    first = false;
                    entry_for(seed, Some(pts[0])).0
                } else {
                    let walk = descend(g, &d, pts[0], level_of(k - 1).max(rho));
                    let at = *walk.last().unwrap();
                    let mut back = walk;
                    back.reverse();
                    let back = simplify(&back, tol);
                    // The straight run from the plunge point to the ring's start joins the chain.
                    let mut joined: Vec<[f64; 2]> = back[1..].to_vec();
                    joined.extend(pts.drain(1..));
                    pts = joined;
                    Entry::Plunge { at }
                };
                prev_end = *pts.last().unwrap();
                any_ring = true;
                chains.push(Chain { entry: ent, pts });
            }
        }
        if !any_ring {
            chains.push(Chain { entry: entry_for(seed, None).0, pts: Vec::new() });
        }
    }

    Ok(finish(inp, ras, chains, cleared))
}

/// Finish a result: mark the ground the chains have been over, give every region that has none an
/// entry of its own (its wall loops need one), and measure the distance to cleared ground.
pub(crate) fn finish(inp: &Input, ras: Raster, mut chains: Vec<Chain>, mut cleared: Vec<bool>) -> Clear {
    let Raster { g, allowed, to_wall, .. } = &ras;
    let (nx, ny) = (g.nx, g.ny);
    let cells = nx * ny;
    let h = g.h;
    let entry_for = |seed_cell: usize, toward: Option<[f64; 2]>| ras.entry_for(inp, seed_cell, toward);
    let mark_seed = |cleared: &mut Vec<bool>, seed_cell: usize, entry: &Entry| ras.mark_seed(cleared, seed_cell, entry);
    // Ground the tool has been over: the ground along every ring and plunge, where the whole cutter is in
    // air once the chain is cut. A plunge for a wall loop goes only here.
    for ch in &chains {
        let mut prev: Option<[f64; 2]> = match &ch.entry {
            Entry::Plunge { at } => Some(*at),
            Entry::Helix { .. } => None,
        };
        for &p in &ch.pts {
            if let Some(a) = prev {
                let len = (p[0] - a[0]).hypot(p[1] - a[1]);
                let n = (len / (h * 0.5)).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let (i, j) = g.cell_of([a[0] + (p[0] - a[0]) * t, a[1] + (p[1] - a[1]) * t]);
                    let c = g.idx(i, j);
                    if allowed[c] {
                        cleared[c] = true;
                    }
                }
            } else {
                let (i, j) = g.cell_of(p);
                let c = g.idx(i, j);
                if allowed[c] {
                    cleared[c] = true;
                }
            }
            prev = Some(p);
        }
    }

    // A region of the tool-centre area the rings do not reach (too narrow for a ring) still needs an
    // entry for its wall loops: one at its roomiest cell.
    let mut seen = vec![false; cells];
    for c in 0..cells {
        if !allowed[c] || seen[c] {
            continue;
        }
        let mut members = Vec::new();
        let mut stack = vec![c];
        seen[c] = true;
        while let Some(x) = stack.pop() {
            members.push(x);
            let (i, j) = (x % nx, x / nx);
            let mut push = |y: usize| {
                if allowed[y] && !seen[y] {
                    seen[y] = true;
                    stack.push(y);
                }
            };
            if i > 0 { push(x - 1); }
            if i + 1 < nx { push(x + 1); }
            if j > 0 { push(x - nx); }
            if j + 1 < ny { push(x + nx); }
        }
        if members.iter().any(|&x| cleared[x]) {
            continue;
        }
        let seed = members.iter().copied().fold(members[0], |best, x| if to_wall[x] > to_wall[best] + 1e-9 { x } else { best });
        let (entry, _) = entry_for(seed, None);
        mark_seed(&mut cleared, seed, &entry);
        chains.push(Chain { entry, pts: Vec::new() });
    }

    let sources_cleared: Vec<usize> = (0..cells).filter(|&c| cleared[c]).collect();
    let to_cleared = fmm(g, allowed, &sources_cleared);
    Clear { chains, grid: ras.g, to_cleared }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Footprint {
        Footprint::new(&[[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]]).unwrap()
    }

    fn circle(cx: f64, cy: f64, r: f64) -> Footprint {
        Footprint::new(&[[cx + r, cy, 1.0], [cx - r, cy, 1.0]]).unwrap()
    }

    const R: f64 = 3.0;
    const AE: f64 = 0.72;

    fn input<'a>(outer: &'a [Footprint], holes: &'a [Footprint]) -> Input<'a> {
        Input { outer, holes, erode_outer: true, tool_r: R, engagement: AE, helix_r: 1.5, climb: true }
    }

    /// A fine raster of the uncut material, for checking what the engine's path does. It is
    /// independent of the engine's own grid, so it cannot share its errors.
    struct Sim {
        g: Grid,
        material: Vec<bool>,
        /// The material as it was when the current chain began. Engagement is measured against it, so a
        /// chain's own cuts a moment ago do not hide the material the tool is cutting now.
        before: Vec<bool>,
    }

    impl Sim {
        fn new(lo: [f64; 2], hi: [f64; 2], in_material: impl Fn([f64; 2]) -> bool) -> Sim {
            let h = 0.05;
            let nx = ((hi[0] - lo[0]) / h).ceil() as usize + 1;
            let ny = ((hi[1] - lo[1]) / h).ceil() as usize + 1;
            let g = Grid { x0: lo[0], y0: lo[1], h, nx, ny };
            let mut material = vec![false; nx * ny];
            for j in 0..ny {
                for i in 0..nx {
                    material[g.idx(i, j)] = in_material(g.centre(i, j));
                }
            }
            let before = material.clone();
            Sim { g, material, before }
        }

        fn begin_chain(&mut self) {
            self.before = self.material.clone();
        }

        fn is_material(&self, p: [f64; 2]) -> bool {
            let (i, j) = self.g.cell_of(p);
            self.before[self.g.idx(i, j)]
        }

        /// The radial engagement at `c`, in mm: the cutter's rim in uncut material gives the engaged angle.
        fn engagement(&self, c: [f64; 2], r: f64) -> f64 {
            const N: usize = 180;
            let inside = (0..N)
                .filter(|&k| {
                    let a = std::f64::consts::TAU * k as f64 / N as f64;
                    self.is_material([c[0] + (r - 0.03) * a.cos(), c[1] + (r - 0.03) * a.sin()])
                })
                .count();
            let theta = std::f64::consts::TAU * inside as f64 / N as f64;
            r * (1.0 - (theta / 2.0).cos())
        }

        fn stamp(&mut self, c: [f64; 2], r: f64) {
            let n = (r / self.g.h).ceil() as i64;
            let (ci, cj) = self.g.cell_of(c);
            for dj in -n..=n {
                for di in -n..=n {
                    let (i, j) = (ci as i64 + di, cj as i64 + dj);
                    if i < 0 || j < 0 || i >= self.g.nx as i64 || j >= self.g.ny as i64 {
                        continue;
                    }
                    let p = self.g.centre(i as usize, j as usize);
                    if (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) <= r * r {
                        let k = self.g.idx(i as usize, j as usize);
                        self.material[k] = false;
                    }
                }
            }
        }

        /// Cut along a polyline in steps of `step`; returns the engagement at each step.
        fn cut(&mut self, from: [f64; 2], to: [f64; 2], r: f64, step: f64) -> Vec<f64> {
            let len = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt();
            let n = (len / step).ceil().max(1.0) as usize;
            let mut out = Vec::new();
            for k in 1..=n {
                let t = k as f64 / n as f64;
                let c = [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
                out.push(self.engagement(c, r));
                self.stamp(c, r);
            }
            out
        }
    }

    fn rect_pocket() -> (Vec<Footprint>, Vec<Footprint>) {
        // A 60 x 40 pocket with a 6 mm tool: the tool-centre region is 54 x 34.
        (vec![rect(-27.0, -17.0, 27.0, 17.0)], vec![])
    }

    /// Run the engine on a pocket and cut it in the simulation, chain by chain. Returns the
    /// engagement of every step of every ring (the entry and the first move out of it excluded),
    /// and the simulation after the rings.
    fn run(outer: &[Footprint], holes: &[Footprint], material: impl Fn([f64; 2]) -> bool) -> (Clear, Sim, Vec<f64>) {
        let clear = clear(&input(outer, holes)).unwrap();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for f in outer {
            let (l, h) = f.bounds();
            for k in 0..2 {
                lo[k] = lo[k].min(l[k] - R - 1.0);
                hi[k] = hi[k].max(h[k] + R + 1.0);
            }
        }
        let mut sim = Sim::new(lo, hi, material);
        let mut eng = Vec::new();
        for ch in &clear.chains {
            sim.begin_chain();
            let mut at = match &ch.entry {
                Entry::Helix { centre, radius, angle } => {
                    // The helix cuts the hole round its centre: stamp the path circle.
                    for k in 0..72 {
                        let a = angle + std::f64::consts::TAU * k as f64 / 72.0;
                        sim.stamp([centre[0] + radius * a.cos(), centre[1] + radius * a.sin()], R);
                    }
                    [centre[0] + radius * angle.cos(), centre[1] + radius * angle.sin()]
                }
                Entry::Plunge { at } => {
                    sim.stamp(*at, R);
                    *at
                }
            };
            // The entry has cut its hole; the ring is measured against that.
            sim.begin_chain();
            for (n, p) in ch.pts.iter().enumerate() {
                let e = sim.cut(at, *p, R, 0.1);
                if n > 0 {
                    eng.extend(e);
                }
                at = *p;
            }
        }
        sim.begin_chain();
        (clear, sim, eng)
    }

    fn in_pocket(p: [f64; 2]) -> bool {
        // A cell centre exactly on the edge is not cut by a tool whose rim only reaches it: leave the edge row out.
        p[0].abs() <= 29.95 && p[1].abs() <= 19.95
    }

    #[test]
    fn a_roomy_pocket_gets_a_helix_entry_and_ring_chains() {
        let (outer, holes) = rect_pocket();
        let c = clear(&input(&outer, &holes)).unwrap();
        assert!(c.chains.len() > 10, "expected many rings, got {}", c.chains.len());
        assert!(matches!(c.chains[0].entry, Entry::Helix { radius, .. } if (radius - 1.5).abs() < 1e-9));
        // Only the first chain of a pocket this simple needs the helix; the rest plunge in cleared air.
        assert!(c.chains[1..].iter().all(|ch| matches!(ch.entry, Entry::Plunge { .. })));
    }

    #[test]
    fn every_ring_point_is_in_the_tool_centre_region() {
        let (outer, holes) = rect_pocket();
        let c = clear(&input(&outer, &holes)).unwrap();
        for ch in &c.chains {
            for p in ch.pts.iter().chain(match &ch.entry {
                Entry::Plunge { at } => Some(at),
                _ => None,
            }) {
                assert!(outer[0].covers(*p, 1e-6), "{p:?} is outside the tool-centre region");
            }
        }
    }

    #[test]
    fn the_engagement_stays_near_the_optimal_load_after_the_entry() {
        let (outer, holes) = rect_pocket();
        let (_, _, eng) = run(&outer, &holes, in_pocket);
        assert!(eng.len() > 1000);
        let mut sorted = eng.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p95 = sorted[sorted.len() * 95 / 100];
        let max = *sorted.last().unwrap();
        eprintln!("engagement: p50 {:.3} p95 {:.3} max {:.3} (optimal {AE})", sorted[sorted.len() / 2], p95, max);
        assert!(p95 <= AE * 1.5, "95th percentile engagement {p95:.3} mm is over 1.5 x the optimal {AE} mm");
        assert!(max <= AE * 2.2, "peak engagement {max:.3} mm is over 2.2 x the optimal {AE} mm");
    }

    #[test]
    fn the_rings_and_the_wall_loop_clear_the_pocket() {
        let (outer, holes) = rect_pocket();
        let (_, mut sim, _) = run(&outer, &holes, in_pocket);
        // The wall loop: the tool-centre region's edge.
        let corners = [[27.0, -17.0], [27.0, 17.0], [-27.0, 17.0], [-27.0, -17.0], [27.0, -17.0]];
        for w in corners.windows(2) {
            sim.begin_chain();
            sim.cut(w[0], w[1], R, 0.1);
        }
        // What is left is the four corners the round tool cannot reach: r^2 (1 - pi/4) each, plus a little for the raster.
        let left = sim.material.iter().filter(|&&m| m).count() as f64 * sim.g.h * sim.g.h;
        let corners_area = 4.0 * R * R * (1.0 - std::f64::consts::FRAC_PI_4);
        eprintln!("left {left:.2} mm2, unreachable corners {corners_area:.2} mm2");
        assert!(left <= corners_area * 1.15 + 1.0, "{left:.2} mm2 of material left; the corners are {corners_area:.2} mm2");
    }

    #[test]
    fn the_same_input_gives_the_same_chains() {
        let (outer, holes) = rect_pocket();
        let a = clear(&input(&outer, &holes)).unwrap();
        let b = clear(&input(&outer, &holes)).unwrap();
        assert_eq!(a.chains, b.chains);
    }

    #[test]
    fn climb_keeps_the_material_on_the_left_and_conventional_reverses_it() {
        let (outer, holes) = rect_pocket();
        let climb = clear(&input(&outer, &holes)).unwrap();
        let mut conv_in = input(&outer, &holes);
        conv_in.climb = false;
        let conv = clear(&conv_in).unwrap();
        // The first ring is a loop round the entry. Climb round a cleared centre is clockwise.
        let signed_area = |pts: &[[f64; 2]]| {
            (0..pts.len()).map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a[0] * b[1] - b[0] * a[1]
            }).sum::<f64>() / 2.0
        };
        assert!(signed_area(&climb.chains[0].pts) < 0.0, "climb should run clockwise");
        assert!(signed_area(&conv.chains[0].pts) > 0.0, "conventional should run counter-clockwise");
    }

    #[test]
    fn an_island_is_never_entered_and_its_surround_is_cleared() {
        let outer = vec![rect(-27.0, -17.0, 27.0, 17.0)];
        // A 10 mm island at the centre, grown by the tool radius.
        let holes = vec![circle(0.0, 0.0, 5.0 + R)];
        let (c, sim, _) = run(&outer, &holes, |p| in_pocket(p) && p[0].hypot(p[1]) > 5.0);
        for ch in &c.chains {
            for p in &ch.pts {
                assert!(!holes[0].contains(*p), "{p:?} is inside the island's tool-centre region");
            }
        }
        // Nothing the tool can reach is left far from the island's wall loop.
        let mut worst: f64 = 0.0;
        for j in 0..sim.g.ny {
            for i in 0..sim.g.nx {
                if sim.material[sim.g.idx(i, j)] {
                    let p = sim.g.centre(i, j);
                    if outer[0].contains(p) && !holes[0].contains(p) {
                        worst = worst.max(outer[0].boundary_distance(p).min(holes[0].boundary_distance(p)));
                    }
                }
            }
        }
        assert!(worst <= 2.0 * AE, "{worst:.3} mm of material left away from the walls");
    }

    #[test]
    fn a_pocket_too_narrow_for_the_helix_plunges_instead() {
        // A 10 mm slot with a 6 mm tool: the tool-centre region is 4 mm wide, so a 1.5 mm helix path
        // radius does not fit with the tool's centre 2 mm from each wall.
        let outer = vec![rect(-27.0, -2.0, 27.0, 2.0)];
        let mut inp = input(&outer, &[]);
        inp.helix_r = 2.5;
        let c = clear(&inp).unwrap();
        assert!(matches!(c.chains[0].entry, Entry::Plunge { .. }), "got {:?}", c.chains[0].entry);
    }

    #[test]
    fn two_separate_regions_each_get_an_entry() {
        let outer = vec![rect(-40.0, -10.0, -15.0, 10.0), rect(15.0, -10.0, 40.0, 10.0)];
        let c = clear(&input(&outer, &[])).unwrap();
        let entries = c.chains.iter().filter(|ch| matches!(ch.entry, Entry::Helix { .. })).count();
        assert_eq!(entries, 2, "one helix per region");
    }

    #[test]
    fn the_wall_loop_is_entered_from_cleared_ground() {
        let (outer, holes) = rect_pocket();
        let (c, sim, _) = run(&outer, &holes, in_pocket);
        // The wall loop's vertices: the corners of the tool-centre region.
        let cand = [[27.0, -17.0], [27.0, 17.0], [-27.0, 17.0], [-27.0, -17.0]];
        let (i, path) = c.wall_entry(&cand).unwrap();
        assert!(i < 4);
        let last = *path.last().unwrap();
        assert!((last[0] - cand[i][0]).abs() < 1e-9 && (last[1] - cand[i][1]).abs() < 1e-9, "the path ends on the vertex");
        // The plunge point is where the rings have already cut: the whole cutter is in air there.
        let first = path[0];
        assert!(outer[0].contains(first));
        let e = sim.engagement(first, R);
        // The plunge point is a grid cell on the path, so up to a cell off it: a sliver of material at most.
        assert!(e < 0.2, "the plunge point has {e:.3} mm of material under the cutter");
        // And it is close: the wall loop takes a strip, not a slot.
        let len: f64 = path.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        assert!(len <= 3.0 * AE, "the run from cleared ground to the wall is {len:.2} mm");
    }

}
