//! Bore (spec 5.9, D-97): the tool-centre path that clears a round hole. At each depth level the tool
//! helixes down at the hole's centre, spirals outward to the wall at a constant radial pitch, then the
//! caller cuts one full circle at the wall. The whole disc is cleared, not a ring.

/// Angle between spiral points. The chord stays within a few thousandths of the spiral for any bore a
/// milling machine takes.
const SPIRAL_STEP: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// What a bore needs from the operation.
pub struct Input {
    pub centre: [f64; 2],
    /// The hole's radius, before the tool and the radial stock to leave are taken off.
    pub radius: f64,
    pub tool_r: f64,
    pub radial_stock: f64,
    /// Radial pitch of the spiral: the width of material each turn cuts.
    pub stepover: f64,
    /// The helix path's radius, as the user set it. It is held within the tool radius, so the helix hole
    /// always covers the centre and no core is left standing.
    pub helix_r: f64,
    pub climb: bool,
}

/// The path of one level, in XY. The helix starts at `centre + helix_r * (cos angle, sin angle)`, the
/// spiral continues from there, and the wall circle starts where the spiral ends.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub centre: [f64; 2],
    pub helix_r: f64,
    pub angle: f64,
    /// Spiral points after the helix's end, the last one on the wall circle.
    pub spiral: Vec<[f64; 2]>,
    /// The tool-centre radius of the wall circle: the hole's radius less the tool radius and the stock.
    pub wall_r: f64,
    /// The angle of the wall circle's start (the spiral's end).
    pub end_angle: f64,
    /// Climb turns clockwise.
    pub cw: bool,
}

/// Plan the path of one level. Refuses a hole the tool does not leave room in.
pub fn path(inp: &Input) -> Result<Path, String> {
    if inp.stepover.is_nan() || inp.stepover <= 0.0 || inp.tool_r.is_nan() || inp.tool_r <= 0.0 || inp.radius.is_nan() {
        return Err("a bore needs a positive stepover, tool radius and hole radius".into());
    }
    let wall_r = inp.radius - inp.tool_r - inp.radial_stock;
    if wall_r < 0.05 * inp.tool_r {
        return Err("the tool is as big as the bore (with the stock to leave): use a drill, or a smaller tool".into());
    }
    let cw = inp.climb;
    let helix_r = inp.helix_r.min(0.9 * inp.tool_r).min(wall_r).max(0.0);
    let sign = if cw { -1.0 } else { 1.0 };
    let span = wall_r - helix_r;
    let mut spiral = Vec::new();
    let end_angle = if span <= 1e-9 {
        0.0
    } else {
        let turns = span / inp.stepover;
        let n = ((std::f64::consts::TAU * turns) / SPIRAL_STEP).ceil().max(1.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let r = helix_r + span * t;
            let a = sign * std::f64::consts::TAU * turns * t;
            spiral.push([inp.centre[0] + r * a.cos(), inp.centre[1] + r * a.sin()]);
        }
        sign * std::f64::consts::TAU * turns
    };
    Ok(Path { centre: inp.centre, helix_r, angle: 0.0, spiral, wall_r, end_angle, cw })
}

#[cfg(test)]
mod tests {
    use super::*;

    const R_TOOL: f64 = 3.175;

    fn input() -> Input {
        // A 40 mm bore with a 6.35 mm tool, 0.4 x D stepover, the helix path at 0.25 x D radius.
        Input { centre: [10.0, -5.0], radius: 20.0, tool_r: R_TOOL, radial_stock: 0.0, stepover: 2.54, helix_r: 0.25 * 2.0 * R_TOOL, climb: true }
    }

    fn radius_of(p: [f64; 2], c: [f64; 2]) -> f64 {
        (p[0] - c[0]).hypot(p[1] - c[1])
    }

    /// An independent raster of the hole's material and the cutting simulation over it.
    struct Sim {
        h: f64,
        lo: [f64; 2],
        n: usize,
        material: Vec<bool>,
    }

    impl Sim {
        fn new(centre: [f64; 2], radius: f64) -> Sim {
            let h = 0.1;
            let lo = [centre[0] - radius - 2.0, centre[1] - radius - 2.0];
            let n = ((2.0 * radius + 4.0) / h) as usize + 1;
            let mut material = vec![false; n * n];
            for j in 0..n {
                for i in 0..n {
                    let p = [lo[0] + (i as f64 + 0.5) * h, lo[1] + (j as f64 + 0.5) * h];
                    material[j * n + i] = radius_of(p, centre) <= radius - 0.05;
                }
            }
            Sim { h, lo, n, material }
        }

        /// Stamp the tool at `c`; returns the area removed, in mm2.
        fn stamp(&mut self, c: [f64; 2], r: f64) -> f64 {
            let reach = (r / self.h).ceil() as i64 + 1;
            let ci = ((c[0] - self.lo[0]) / self.h) as i64;
            let cj = ((c[1] - self.lo[1]) / self.h) as i64;
            let mut removed = 0usize;
            for dj in -reach..=reach {
                for di in -reach..=reach {
                    let (i, j) = (ci + di, cj + dj);
                    if i < 0 || j < 0 || i >= self.n as i64 || j >= self.n as i64 {
                        continue;
                    }
                    let p = [self.lo[0] + (i as f64 + 0.5) * self.h, self.lo[1] + (j as f64 + 0.5) * self.h];
                    let k = j as usize * self.n + i as usize;
                    if self.material[k] && radius_of(p, c) <= r {
                        self.material[k] = false;
                        removed += 1;
                    }
                }
            }
            removed as f64 * self.h * self.h
        }

        fn left(&self) -> f64 {
            self.material.iter().filter(|&&m| m).count() as f64 * self.h * self.h
        }
    }

    /// Cut a path in the simulation: a closed ring for the helix, the spiral, the wall circle. Returns the
    /// removal rate (area per mm of path) of each spiral step.
    fn cut(p: &Path, sim: &mut Sim) -> Vec<f64> {
        let sign = if p.cw { -1.0 } else { 1.0 };
        for k in 0..72 {
            let a = p.angle + sign * std::f64::consts::TAU * k as f64 / 72.0;
            sim.stamp([p.centre[0] + p.helix_r * a.cos(), p.centre[1] + p.helix_r * a.sin()], R_TOOL);
        }
        let mut rates = Vec::new();
        let mut at = [p.centre[0] + p.helix_r * p.angle.cos(), p.centre[1] + p.helix_r * p.angle.sin()];
        for q in &p.spiral {
            let len = (q[0] - at[0]).hypot(q[1] - at[1]);
            let steps = (len / 0.05).ceil().max(1.0) as usize;
            let mut removed = 0.0;
            for k in 1..=steps {
                let t = k as f64 / steps as f64;
                removed += sim.stamp([at[0] + (q[0] - at[0]) * t, at[1] + (q[1] - at[1]) * t], R_TOOL);
            }
            rates.push(removed / len.max(1e-9));
            at = *q;
        }
        for k in 0..=360 {
            let a = p.end_angle + sign * std::f64::consts::TAU * k as f64 / 360.0;
            sim.stamp([p.centre[0] + p.wall_r * a.cos(), p.centre[1] + p.wall_r * a.sin()], R_TOOL);
        }
        rates
    }

    #[test]
    fn the_spiral_grows_from_the_helix_to_the_wall_at_the_stepover_pitch() {
        let inp = input();
        let p = path(&inp).unwrap();
        assert!((p.wall_r - (20.0 - R_TOOL)).abs() < 1e-9);
        assert!((p.helix_r - 1.5875).abs() < 1e-9, "the helix keeps the user's radius when it covers the centre");
        let radii: Vec<f64> = p.spiral.iter().map(|q| radius_of(*q, p.centre)).collect();
        assert!(radii.windows(2).all(|w| w[1] > w[0] - 1e-12), "the spiral only grows");
        assert!((radii.last().unwrap() - p.wall_r).abs() < 1e-9, "it ends on the wall circle");
        assert!((radii[0] - p.helix_r) < 0.1, "it starts at the helix");
        // One turn takes the radius out by the stepover: the turns are (wall - helix) / stepover.
        let turns = (p.wall_r - p.helix_r) / inp.stepover;
        assert!((p.end_angle.abs() / std::f64::consts::TAU - turns).abs() < 1e-9);
    }

    #[test]
    fn the_whole_disc_is_cleared_and_the_wall_is_cut_at_the_hole_radius() {
        let inp = input();
        let p = path(&inp).unwrap();
        let mut sim = Sim::new(inp.centre, inp.radius);
        cut(&p, &mut sim);
        let left = sim.left();
        assert!(left < 1.0, "{left:.3} mm2 of the disc is left (the hole is {:.0} mm2)", std::f64::consts::PI * 400.0);
    }

    #[test]
    fn the_load_along_the_spiral_follows_the_stepover() {
        let inp = input();
        let p = path(&inp).unwrap();
        let mut sim = Sim::new(inp.centre, inp.radius);
        let mut rates = cut(&p, &mut sim);
        // Skip the first turn, which runs inside the helix's own hole.
        let skip = (std::f64::consts::TAU / SPIRAL_STEP) as usize + 1;
        rates.drain(..skip.min(rates.len()));
        rates.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = rates[rates.len() / 2];
        assert!((median / inp.stepover - 1.0).abs() < 0.2, "median load {median:.3} mm against the {:.2} mm stepover", inp.stepover);
        assert!(*rates.last().unwrap() < 2.0 * inp.stepover, "peak load {:.3} mm", rates.last().unwrap());
    }

    #[test]
    fn climb_turns_clockwise_and_conventional_the_other_way() {
        let turn = |climb: bool| {
            let p = path(&Input { climb, ..input() }).unwrap();
            let a0 = (p.spiral[0][1] - p.centre[1]).atan2(p.spiral[0][0] - p.centre[0]);
            let a1 = (p.spiral[10][1] - p.centre[1]).atan2(p.spiral[10][0] - p.centre[0]);
            ((a1 - a0 + 3.0 * std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI, p.cw)
        };
        let (d, cw) = turn(true);
        assert!(d < 0.0 && cw, "climb is clockwise");
        let (d, cw) = turn(false);
        assert!(d > 0.0 && !cw, "conventional is counter-clockwise");
    }

    #[test]
    fn a_helix_wider_than_the_tool_is_held_within_the_tool_radius() {
        let p = path(&Input { helix_r: 10.0, ..input() }).unwrap();
        assert!((p.helix_r - 0.9 * R_TOOL).abs() < 1e-9, "no core may stand inside the helix: {}", p.helix_r);
    }

    #[test]
    fn stock_to_leave_keeps_the_wall_circle_off_the_wall() {
        let p = path(&Input { radial_stock: 0.5, ..input() }).unwrap();
        assert!((p.wall_r - (20.0 - R_TOOL - 0.5)).abs() < 1e-9);
    }

    #[test]
    fn a_tool_as_big_as_the_bore_is_refused() {
        let err = path(&Input { radius: R_TOOL, ..input() }).unwrap_err();
        assert!(err.contains("drill"), "{err}");
        let err = path(&Input { radius: R_TOOL + 0.5, radial_stock: 0.5, ..input() }).unwrap_err();
        assert!(err.contains("drill"), "{err}");
    }

    #[test]
    fn a_bore_barely_bigger_than_the_tool_is_one_circle() {
        // Wall circle radius 0.5: the helix path is held inside it, and there is almost no spiral.
        let p = path(&Input { radius: R_TOOL + 0.5, ..input() }).unwrap();
        assert!(p.helix_r <= p.wall_r + 1e-12);
        assert!(p.spiral.last().is_none_or(|q| (radius_of(*q, p.centre) - p.wall_r).abs() < 1e-9));
    }

    #[test]
    fn the_same_input_gives_the_same_path() {
        assert_eq!(path(&input()).unwrap(), path(&input()).unwrap());
    }
}
