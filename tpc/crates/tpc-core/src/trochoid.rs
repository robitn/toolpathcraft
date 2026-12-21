//! Trochoidal slotting (spec 5.8, D-96): the tool-centre path for a slot too narrow for adaptive rings.
//! The tool loops round in circles that advance along the slot, so each loop cuts a thin crescent and
//! the radial load stays low however narrow the slot.

use crate::adaptive::{contour, finish, fmm, raster, Chain, Clear, Entry, Input, MAX_CELLS, MIN_CELL};

/// Loop points per revolution. The chord of a loop is within a few thousandths of its circle.
const POINTS_PER_LOOP: usize = 32;
/// The widest slot trochoidal loops are for, in tool diameters. Wider, the adaptive rings are the better cut.
const MAX_SLOT_DIAMETERS: f64 = 3.0;

/// One cross-section of the slot: where the loops are centred, and how far they may reach.
#[derive(Clone, Copy)]
struct Station {
    s: f64,
    m: [f64; 2],
    rho: f64,
}

/// Plan the loops for a slot (spec 5.8). `inp.engagement` is the advance per loop, in mm.
pub fn slot(inp: &Input) -> Result<Clear, String> {
    if inp.outer.is_empty() {
        return Ok(Clear::empty());
    }
    let adv = inp.engagement;
    if adv.is_nan() || adv <= 0.0 || inp.tool_r.is_nan() || inp.tool_r <= 0.0 {
        return Err("trochoidal slotting needs a positive advance and tool radius".into());
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for f in inp.outer {
        let (l, u) = f.bounds();
        for k in 0..2 {
            lo[k] = lo[k].min(l[k]);
            hi[k] = hi[k].max(u[k]);
        }
    }
    let area = ((hi[0] - lo[0]) * (hi[1] - lo[1])).max(1e-6);
    let h = (inp.tool_r / 30.0).max((area / MAX_CELLS).sqrt()).max(MIN_CELL);
    let ras = raster(inp, lo, hi, h);
    let g = &ras.g;
    let (nx, ny) = (g.nx, g.ny);
    let cells = nx * ny;
    let gap = 1.5 * h;
    let ok: Vec<bool> = (0..cells).map(|c| ras.allowed[c] && ras.to_wall[c] - h * 0.5 >= gap).collect();
    if !ras.allowed.iter().any(|&a| a) {
        let cleared = vec![false; cells];
        return Ok(finish(inp, ras, Vec::new(), cleared));
    }
    if !ok.iter().any(|&a| a) {
        return Err("the slot is too narrow for trochoidal loops: it is hardly wider than the tool plus the stock to leave".into());
    }

    // The largest connected part of the loop domain is the slot; the first cell in scan order breaks a tie.
    let mut label = vec![false; cells];
    let mut best: Vec<usize> = Vec::new();
    for c in 0..cells {
        if !ok[c] || label[c] {
            continue;
        }
        let mut members = Vec::new();
        let mut stack = vec![c];
        label[c] = true;
        while let Some(x) = stack.pop() {
            members.push(x);
            let (i, j) = (x % nx, x / nx);
            let mut push = |y: usize| {
                if ok[y] && !label[y] {
                    label[y] = true;
                    stack.push(y);
                }
            };
            if i > 0 { push(x - 1); }
            if i + 1 < nx { push(x + 1); }
            if j > 0 { push(x - nx); }
            if j + 1 < ny { push(x + nx); }
        }
        if members.len() > best.len() {
            members.sort_unstable();
            best = members;
        }
    }
    let mut domain = vec![false; cells];
    for &c in &best {
        domain[c] = true;
    }
    // The two ends: the cell farthest from any start, then the cell farthest from that one.
    let far = |from: usize, d: &[f64]| -> usize {
        let _ = from;
        best.iter().copied().fold(best[0], |b, c| if d[c].is_finite() && d[c] > d[b] + 1e-9 { c } else { b })
    };
    let d0 = fmm(g, &domain, &[best[0]]);
    let p1 = far(best[0], &d0);
    let d1 = fmm(g, &domain, &[p1]);
    let p2 = far(p1, &d1);
    let reach = d1[p2];

    // Stations every quarter advance along the slot: the isoline of the distance from the first end.
    let delta = adv / 4.0;
    let n_levels = (reach / delta).floor() as usize;
    if n_levels < 2 {
        return Err("the slot is too short for trochoidal loops".into());
    }
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); n_levels + 1];
    for &c in &best {
        let (i, j) = (c % nx, c / nx);
        if i + 1 >= nx || j + 1 >= ny || !(domain[c + 1] && domain[c + nx] && domain[c + nx + 1]) {
            continue;
        }
        let v = [d1[c], d1[c + 1], d1[c + nx], d1[c + nx + 1]];
        if v.iter().any(|x| !x.is_finite()) {
            continue;
        }
        let (vlo, vhi) = (v.iter().cloned().fold(f64::INFINITY, f64::min), v.iter().cloned().fold(0.0, f64::max));
        let mut k = ((vlo / delta).floor() as i64).max(1) as usize;
        while k <= n_levels && k as f64 * delta <= vhi {
            if k as f64 * delta > vlo {
                buckets[k].push(c as u32);
            }
            k += 1;
        }
    }
    let p1_at = g.centre(p1 % nx, p1 / nx);
    let p2_at = g.centre(p2 % nx, p2 / nx);
    let clear_radius = |m: [f64; 2]| -> f64 {
        let (i, j) = g.cell_of(m);
        (ras.to_wall[g.idx(i, j)] - h * 0.5 - gap).max(0.0)
    };
    // The cross-sections: where each isoline's midpoint is, and how far the tool centre may go from it.
    let mut raw: Vec<([f64; 2], f64)> = Vec::new();
    let mut last = p1_at;
    for (k, bucket) in buckets.iter().enumerate().skip(1) {
        let lines = contour(g, &d1, k as f64 * delta, bucket);
        // The cross-section nearest the last one; the isoline's midpoint by length is the loop centre.
        let pick = lines.iter().filter(|l| l.len() >= 2).map(|l| arc_midpoint(l)).min_by(|a, b| {
            let da = (a[0] - last[0]).hypot(a[1] - last[1]);
            let db = (b[0] - last[0]).hypot(b[1] - last[1]);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        if let Some(m) = pick {
            last = m;
            raw.push((m, clear_radius(m)));
        }
    }
    let _ = p2_at;
    // A flat slot end pinches the clear radius to nothing. The loops stop where it falls well below what
    // the slot offers within half a tool diameter either way, so the last loops are full size and the
    // corners are left to the wall pass.
    let window = ((0.4 * 2.0 * inp.tool_r) / delta).ceil() as usize;
    let keep: Vec<bool> = (0..raw.len())
        .map(|k| {
            let (lo_k, hi_k) = (k.saturating_sub(window), (k + window).min(raw.len() - 1));
            let m = raw[lo_k..=hi_k].iter().map(|r| r.1).fold(0.0, f64::max);
            raw[k].1 >= 0.85 * m && raw[k].1 > 0.0
        })
        .collect();
    // The longest unbroken run of kept stations.
    let (mut best_run, mut run_start) = ((0usize, 0usize), 0usize);
    for (k, kept) in keep.iter().copied().chain(std::iter::once(false)).enumerate() {
        if !kept {
            if k > run_start && k - run_start > best_run.1 - best_run.0 {
                best_run = (run_start, k);
            }
            run_start = k + 1;
        }
    }
    if best_run.1 - best_run.0 < 2 {
        return Err("the slot is too short for trochoidal loops".into());
    }
    let mut stations: Vec<Station> = raw[best_run.0..best_run.1].iter().map(|r| Station { s: 0.0, m: r.0, rho: r.1 }).collect();
    smooth_stations(&mut stations);
    // Near a flat end the isolines of the distance from the corner are arcs round that corner, not
    // cross-sections, and the trimming above drops them until they span the slot: about one slot width
    // short of each end. Carry the centreline on, straight, while a full-size loop still fits.
    let n_ext = |from: [f64; 2], dir: [f64; 2], rho_ref: f64| -> Vec<Station> {
        let side = [-dir[1], dir[0]];
        let probe = |m: [f64; 2]| -> Option<f64> {
            if m[0] < g.x0 || m[1] < g.y0 {
                return None;
            }
            let (i, j) = g.cell_of(m);
            (i < nx && j < ny && ok[g.idx(i, j)]).then(|| clear_radius(m))
        };
        let mut out: Vec<Station> = Vec::new();
        let mut at = from;
        for _ in 0..((reach / delta) as usize) {
            let next = [at[0] + dir[0] * delta, at[1] + dir[1] * delta];
            // Where the end stations sit across the slot is not exact: re-centre on the roomiest point
            // within half a tool radius either way, the nearest to the line winning a tie.
            let steps = (0.5 * inp.tool_r / h).ceil() as i64;
            let mut best: Option<([f64; 2], f64)> = None;
            for q in 0..=2 * steps {
                let off = if q % 2 == 0 { q / 2 } else { -(q + 1) / 2 } as f64 * h;
                let m = [next[0] + side[0] * off, next[1] + side[1] * off];
                if let Some(rho) = probe(m) {
                    if best.is_none_or(|b| rho > b.1 + 1e-9) {
                        best = Some((m, rho));
                    }
                }
            }
            match best {
                Some((m, rho)) if rho >= 0.85 * rho_ref => {
                    out.push(Station { s: 0.0, m, rho });
                    at = m;
                }
                _ => break,
            }
        }
        out
    };
    if stations.len() >= 2 {
        let unit = |a: [f64; 2], b: [f64; 2]| {
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        };
        let n = stations.len();
        let base = window.clamp(1, n - 1);
        let near = |range: std::ops::Range<usize>| stations[range].iter().map(|st| st.rho).fold(0.0, f64::max);
        let head_ref = near(0..window.min(n));
        let tail_ref = near(n.saturating_sub(window)..n);
        let head = n_ext(stations[0].m, unit(stations[base].m, stations[0].m), head_ref);
        let tail = n_ext(stations[n - 1].m, unit(stations[n - 1 - base].m, stations[n - 1].m), tail_ref);
        let mut all: Vec<Station> = head.into_iter().rev().collect();
        all.extend(stations.iter().copied());
        all.extend(tail);
        stations = all;
    }
    // The distance along the slot is the length of the centreline.
    let mut run = 0.0;
    for k in 1..stations.len() {
        run += (stations[k].m[0] - stations[k - 1].m[0]).hypot(stations[k].m[1] - stations[k - 1].m[1]);
        stations[k].s = run;
    }
    let reach = run;
    let widest = stations.iter().map(|st| st.rho).fold(0.0, f64::max);
    if widest > MAX_SLOT_DIAMETERS * inp.tool_r {
        return Err(format!(
            "the region is wider than {MAX_SLOT_DIAMETERS} tool diameters across its loops: use Adaptive for a wide pocket"
        ));
    }

    // The entry: the first station roomy enough for the helix, or the roomiest if none is.
    let mut helix_r = inp.helix_r;
    let roomiest = stations.iter().map(|st| st.rho).fold(0.0, f64::max);
    if helix_r > roomiest * 0.98 {
        helix_r = roomiest * 0.98;
    }
    let use_helix = helix_r >= 0.1 * inp.tool_r;
    let j0 = if use_helix {
        stations.iter().position(|st| st.rho >= helix_r).unwrap_or(0)
    } else {
        stations.iter().enumerate().fold(0, |b, (i, st)| if st.rho > stations[b].rho + 1e-9 { i } else { b })
    };
    let st0 = stations[j0];
    let tangent = {
        let a = stations[j0.saturating_sub(1)].m;
        let b = stations[(j0 + 1).min(stations.len() - 1)].m;
        (b[1] - a[1]).atan2(b[0] - a[0])
    };
    let angle = tangent + std::f64::consts::FRAC_PI_2;
    let entry = if use_helix { Entry::Helix { centre: st0.m, radius: helix_r, angle } } else { Entry::Plunge { at: st0.m } };

    let mut chains = Vec::new();
    let forward = loops(&stations, st0.s, reach, true, angle, adv, inp.climb);
    chains.push(Chain { entry: entry.clone(), pts: forward });
    if st0.s > adv {
        let back = loops(&stations, st0.s, 0.0, false, angle, adv, inp.climb);
        chains.push(Chain { entry: Entry::Plunge { at: st0.m }, pts: back });
    }
    let mut cleared = vec![false; cells];
    let (ci, cj) = g.cell_of(st0.m);
    ras.mark_seed(&mut cleared, g.idx(ci, cj), &entry);
    Ok(finish(inp, ras, chains, cleared))
}

/// The point halfway along a polyline, by length.
fn arc_midpoint(l: &[[f64; 2]]) -> [f64; 2] {
    let total: f64 = l.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    let mut left = total / 2.0;
    for w in l.windows(2) {
        let seg = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        if left <= seg && seg > 0.0 {
            let t = left / seg;
            return [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
        }
        left -= seg;
    }
    l[l.len() - 1]
}

/// Smooth the stations' centres and reaches along the slot, two passes of 1-2-1, ends fixed.
fn smooth_stations(st: &mut [Station]) {
    let n = st.len();
    if n < 4 {
        return;
    }
    for _ in 0..4 {
        let old = st.to_vec();
        for i in 1..n - 1 {
            for k in 0..2 {
                st[i].m[k] = 0.25 * old[i - 1].m[k] + 0.5 * old[i].m[k] + 0.25 * old[i + 1].m[k];
            }
            st[i].rho = 0.25 * old[i - 1].rho + 0.5 * old[i].rho + 0.25 * old[i + 1].rho;
        }
    }
}

/// The loop centre and reach at distance `s` along the slot, by linear interpolation.
fn at(st: &[Station], s: f64) -> ([f64; 2], f64) {
    if s <= st[0].s {
        return (st[0].m, st[0].rho);
    }
    let i = st.partition_point(|x| x.s <= s);
    if i >= st.len() {
        let l = st[st.len() - 1];
        return (l.m, l.rho);
    }
    let (a, b) = (st[i - 1], st[i]);
    let t = ((s - a.s) / (b.s - a.s).max(1e-12)).clamp(0.0, 1.0);
    ([a.m[0] + (b.m[0] - a.m[0]) * t, a.m[1] + (b.m[1] - a.m[1]) * t], a.rho + (b.rho - a.rho) * t)
}

/// Loops from `from` to `to` along the slot, one revolution for each `adv`. Climb turns clockwise,
/// whichever way the loops advance.
fn loops(st: &[Station], from: f64, to: f64, forward: bool, angle: f64, adv: f64, climb: bool) -> Vec<[f64; 2]> {
    let sign = if climb { -1.0 } else { 1.0 };
    let ds = adv / POINTS_PER_LOOP as f64;
    let mut out = Vec::new();
    let mut theta = angle;
    let mut s = from;
    // Safety limit: one point per advance fraction over the whole slot, with room to spare.
    let cap = ((to - from).abs() / ds).ceil() as usize + POINTS_PER_LOOP + 2;
    for _ in 0..cap {
        let (m, rho) = at(st, s);
        out.push([m[0] + rho * theta.cos(), m[1] + rho * theta.sin()]);
        theta += sign * std::f64::consts::TAU / POINTS_PER_LOOP as f64;
        s += if forward { ds } else { -ds };
        if (forward && s > to) || (!forward && s < to) {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptive::Grid;
    use tpc_geom::offset::Footprint;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Footprint {
        Footprint::new(&[[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]]).unwrap()
    }

    const R: f64 = 3.0;
    /// The advance per loop: 0.1 x the 6 mm diameter.
    const ADV: f64 = 0.6;

    fn input<'a>(outer: &'a [Footprint]) -> Input<'a> {
        Input { outer, holes: &[], erode_outer: true, tool_r: R, engagement: ADV, helix_r: 0.75, climb: true }
    }

    /// A 40 x 8 slot with a 6 mm tool: the tool-centre region is 34 x 2.
    fn straight() -> Vec<Footprint> {
        vec![rect(-17.0, -1.0, 17.0, 1.0)]
    }

    /// A fine raster of the uncut material, independent of the engine's own grid.
    struct Sim {
        g: Grid,
        material: Vec<bool>,
        /// The material as it was when the current loop began: the engagement is measured against it, so
        /// the loop's own cuts a moment ago do not hide what the tool is cutting now.
        before: Vec<bool>,
        /// The cutter radius.
        r: f64,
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
            Sim { g, material, before, r: R }
        }

        fn with_radius(mut self, r: f64) -> Sim {
            self.r = r;
            self
        }

        fn begin_loop(&mut self) {
            self.before = self.material.clone();
        }

        /// The radial engagement at `c`, in mm: the cutter's rim inside the material of the loop's start.
        fn engagement(&self, c: [f64; 2]) -> f64 {
            const N: usize = 180;
            let inside = (0..N)
                .filter(|&k| {
                    let a = std::f64::consts::TAU * k as f64 / N as f64;
                    let (i, j) = self.g.cell_of([c[0] + (self.r - 0.03) * a.cos(), c[1] + (self.r - 0.03) * a.sin()]);
                    self.before[self.g.idx(i, j)]
                })
                .count();
            let theta = std::f64::consts::TAU * inside as f64 / N as f64;
            self.r * (1.0 - (theta / 2.0).cos())
        }

        /// Stamp the cutter at `c`; returns the area removed, in mm2.
        fn stamp(&mut self, c: [f64; 2]) -> f64 {
            let n = (self.r / self.g.h).ceil() as i64;
            let (ci, cj) = self.g.cell_of(c);
            let mut removed = 0usize;
            for dj in -n..=n {
                for di in -n..=n {
                    let (i, j) = (ci as i64 + di, cj as i64 + dj);
                    if i < 0 || j < 0 || i >= self.g.nx as i64 || j >= self.g.ny as i64 {
                        continue;
                    }
                    let p = self.g.centre(i as usize, j as usize);
                    if (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) <= self.r * self.r {
                        let k = self.g.idx(i as usize, j as usize);
                        if self.material[k] {
                            self.material[k] = false;
                            removed += 1;
                        }
                    }
                }
            }
            removed as f64 * self.g.h * self.g.h
        }

        /// Cut along a line in steps of `step`; returns the removal rate of each step: area removed per
        /// mm of path, which is the average radial depth of cut over the step.
        fn cut(&mut self, from: [f64; 2], to: [f64; 2], step: f64) -> Vec<f64> {
            let len = (to[0] - from[0]).hypot(to[1] - from[1]);
            let n = (len / step).ceil().max(1.0) as usize;
            let mut out = Vec::new();
            for k in 1..=n {
                let t = k as f64 / n as f64;
                let c = [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
                out.push(self.stamp(c) / (len / n as f64).max(1e-9));
            }
            out
        }
    }

    /// Cut every chain in the simulation; returns the radial engagement of every loop step.
    fn run(c: &Clear, sim: &mut Sim) -> Vec<f64> {
        let mut eng = Vec::new();
        for ch in &c.chains {
            let mut at = match &ch.entry {
                Entry::Helix { centre, radius, angle } => {
                    for k in 0..72 {
                        let a = angle + std::f64::consts::TAU * k as f64 / 72.0;
                        sim.stamp([centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]);
                    }
                    [centre[0] + radius * angle.cos(), centre[1] + radius * angle.sin()]
                }
                Entry::Plunge { at } => {
                    sim.stamp(*at);
                    *at
                }
            };
            for (n, p) in ch.pts.iter().enumerate() {
                if n % 32 == 0 {
                    sim.begin_loop();
                }
                let len = (p[0] - at[0]).hypot(p[1] - at[1]);
                let steps = (len / 0.05).ceil().max(1.0) as usize;
                for k in 1..=steps {
                    let t = k as f64 / steps as f64;
                    let q = [at[0] + (p[0] - at[0]) * t, at[1] + (p[1] - at[1]) * t];
                    if n > 0 {
                        eng.push(sim.engagement(q));
                    }
                    sim.stamp(q);
                }
                at = *p;
            }
        }
        eng
    }

    fn wall_loop(sim: &mut Sim, corners: &[[f64; 2]]) {
        for w in corners.windows(2) {
            sim.cut(w[0], w[1], 0.05);
        }
    }


    #[test]
    fn a_straight_slot_gets_a_helix_at_one_end_and_loops_along_it() {
        let outer = straight();
        let c = slot(&input(&outer)).unwrap();
        // The slot is full width from its first loop, so the helix goes at that end and the loops run
        // the whole slot one way.
        assert_eq!(c.chains.len(), 1);
        assert!(matches!(c.chains[0].entry, Entry::Helix { radius, .. } if (radius - 0.75).abs() < 1e-9));
        // About one loop per advance along the slot, 32 points a loop.
        let points: usize = c.chains.iter().map(|ch| ch.pts.len()).sum();
        let loops = 34.0 / ADV;
        assert!(points as f64 > loops * 20.0, "only {points} points for {loops:.0} loops");
    }

    /// A smaller tool in the same 40 x 8 slot has a wider loop region and so a longer flat end to cover.
    /// The loops must reach the slot ends, or the wall pass takes a full-width cut into uncleared ground.
    #[test]
    fn a_smaller_tool_still_clears_the_slot_ends() {
        for r in [3.0, 2.0, 1.5] {
            let outer = vec![rect(-20.0 + r, -4.0 + r, 20.0 - r, 4.0 - r)];
            let inp = Input { outer: &outer, holes: &[], erode_outer: true, tool_r: r, engagement: 0.2 * r, helix_r: 0.5 * r, climb: true };
            let c = slot(&inp).unwrap();
            let mut sim = Sim::new([-24.0, -8.0], [24.0, 8.0], |p| p[0].abs() <= 19.95 && p[1].abs() <= 3.95).with_radius(r);
            // The loops reach both ends of the slot, not stop a slot width short.
            let xs: Vec<f64> = c.chains.iter().flat_map(|ch| ch.pts.iter().map(|p| p[0])).collect();
            let (xmin, xmax) = (xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
            assert!(xmin <= -(20.0 - r) + 0.3 * r && xmax >= 20.0 - r - 0.3 * r || r >= 3.0, "r={r}: loops span {xmin:.2} .. {xmax:.2}");
            run(&c, &mut sim);
            let before_wall = sim.material.iter().filter(|&&m| m).count() as f64 * sim.g.h * sim.g.h;
            let (x, y) = (20.0 - r, 4.0 - r);
            let mut worst: f64 = 0.0;
            // The wall pass starts with a plunge at its first corner: not a sideways cut.
            sim.stamp([x, -y]);
            for w in [[x, -y], [x, y], [-x, y], [-x, -y], [x, -y]].windows(2) {
                let rates = sim.cut(w[0], w[1], 0.05);
                // A round tool cannot reach the slot's corners: leave half a radius at each side's ends out.
                let skip = ((0.5 * r / 0.05) as usize).max(1);
                let mx = rates.iter().cloned().enumerate().filter(|(k, _)| *k >= skip && *k + skip < rates.len()).fold(0.0_f64, |b, (_, v)| b.max(v));
                worst = worst.max(mx);
            }
            let left = sim.material.iter().filter(|&&m| m).count() as f64 * sim.g.h * sim.g.h;
            let corners = 4.0 * r * r * (1.0 - std::f64::consts::FRAC_PI_4);
            eprintln!("r={r}: before wall pass {before_wall:.1} mm2, widest wall cut {worst:.2} mm, left {left:.2} (corners {corners:.2})");
            assert!(worst <= 1.4 * r, "r={r}: the wall pass cuts {worst:.2} mm wide into uncleared ground");
            assert!(left <= corners * 1.15 + 1.0, "r={r}: {left:.2} mm2 left; the corners are {corners:.2} mm2");
        }
    }


    #[test]
    fn every_point_stays_in_the_tool_centre_region() {
        let outer = straight();
        let c = slot(&input(&outer)).unwrap();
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
    fn the_loops_and_the_wall_pass_clear_the_slot() {
        let outer = straight();
        let c = slot(&input(&outer)).unwrap();
        // The slot is 40 x 8: the tool-centre region grown by the tool radius. Leave the edge row out.
        let mut sim = Sim::new([-24.0, -8.0], [24.0, 8.0], |p| p[0].abs() <= 19.95 && p[1].abs() <= 3.95);
        run(&c, &mut sim);
        wall_loop(&mut sim, &[[17.0, -1.0], [17.0, 1.0], [-17.0, 1.0], [-17.0, -1.0], [17.0, -1.0]]);
        let left = sim.material.iter().filter(|&&m| m).count() as f64 * sim.g.h * sim.g.h;
        let corners = 4.0 * R * R * (1.0 - std::f64::consts::FRAC_PI_4);
        eprintln!("left {left:.2} mm2, unreachable corners {corners:.2} mm2");
        assert!(left <= corners * 1.15 + 1.0, "{left:.2} mm2 left; the corners are {corners:.2} mm2");
    }

    #[test]
    fn the_radial_engagement_follows_the_advance() {
        let outer = straight();
        let c = slot(&input(&outer)).unwrap();
        let mut sim = Sim::new([-24.0, -8.0], [24.0, 8.0], |p| p[0].abs() <= 19.95 && p[1].abs() <= 3.95);
        let mut eng = run(&c, &mut sim);
        eng.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p95 = eng[eng.len() * 95 / 100];
        let max = *eng.last().unwrap();
        eprintln!("engagement: p50 {:.3} p95 {:.3} max {:.3} (advance {ADV})", eng[eng.len() / 2], p95, max);
        // The median is the advance. The loop's sides, where the cutter meets the wall, run higher.
        let median = eng[eng.len() / 2];
        assert!((median - ADV).abs() <= 0.2 * ADV, "median engagement {median:.3} mm is not near the advance {ADV} mm");
        assert!(p95 <= ADV * 3.0, "95th percentile engagement {p95:.3} mm is over 3 x the advance {ADV} mm");
        assert!(max <= ADV * 3.3, "peak engagement {max:.3} mm is over 3.3 x the advance {ADV} mm");
    }

    #[test]
    fn climb_loops_run_clockwise_and_conventional_loops_the_other_way() {
        let turning = |pts: &[[f64; 2]]| -> f64 {
            pts.windows(3)
                .map(|w| {
                    let a = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                    let b = [w[2][0] - w[1][0], w[2][1] - w[1][1]];
                    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
                })
                .sum()
        };
        let outer = straight();
        let climb = slot(&input(&outer)).unwrap();
        let mut conv_in = input(&outer);
        conv_in.climb = false;
        let conv = slot(&conv_in).unwrap();
        assert!(turning(&climb.chains[0].pts) < -6.0, "climb loops turn clockwise");
        assert!(turning(&conv.chains[0].pts) > 6.0, "conventional loops turn counter-clockwise");
    }

    #[test]
    fn the_same_input_gives_the_same_chains() {
        let outer = straight();
        assert_eq!(slot(&input(&outer)).unwrap().chains, slot(&input(&outer)).unwrap().chains);
    }

    #[test]
    fn a_region_wider_than_three_diameters_is_refused() {
        let outer = vec![rect(-20.0, -15.0, 20.0, 15.0)];
        let err = slot(&input(&outer)).err().expect("a wide region is refused");
        assert!(err.contains("Adaptive"), "{err}");
    }

    #[test]
    fn a_slot_barely_wider_than_the_tool_is_refused() {
        let outer = vec![rect(-17.0, -0.1, 17.0, 0.1)];
        let err = slot(&input(&outer)).err().expect("a hairline region is refused");
        assert!(err.contains("narrow"), "{err}");
    }

    #[test]
    fn an_l_shaped_slot_is_cleared_round_its_corner() {
        let l = Footprint::new(&[
            [-17.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 17.0, 0.0],
            [-1.0, 17.0, 0.0],
            [-1.0, 1.0, 0.0],
            [-17.0, 1.0, 0.0],
        ])
        .unwrap();
        let outer = vec![l];
        let c = slot(&input(&outer)).unwrap();
        for ch in &c.chains {
            for p in &ch.pts {
                assert!(outer[0].covers(*p, 1e-6), "{p:?} is outside the L");
            }
        }
        // The slot is the L grown by the tool radius: material within 3 mm of the L.
        let inside_l = |p: [f64; 2]| outer[0].contains(p) || outer[0].boundary_distance(p) <= R - 0.05;
        let mut sim = Sim::new([-24.0, -8.0], [8.0, 24.0], inside_l);
        run(&c, &mut sim);
        wall_loop(&mut sim, &[[-17.0, -1.0], [1.0, -1.0], [1.0, 17.0], [-1.0, 17.0], [-1.0, 1.0], [-17.0, 1.0], [-17.0, -1.0]]);
        let left = sim.material.iter().filter(|&&m| m).count() as f64 * sim.g.h * sim.g.h;
        let corners = 5.0 * R * R * (1.0 - std::f64::consts::FRAC_PI_4);
        eprintln!("L left {left:.2} mm2, corners {corners:.2} mm2");
        assert!(left <= corners * 1.2 + 2.0, "{left:.2} mm2 left in the L; its corners are {corners:.2} mm2");
    }

}
