//! Post-processing (spec Section 7): the Rust emitter core turns the planner's
//! event stream into neutral motion, and a Rhai dialect script formats the
//! words (D-13). Units are mm. Scripts are embedded at build time.

use rhai::{Dynamic, Engine, Scope, AST};
use tpc_core::ir::{ClPoint, CycleKind, Event, FeedMode, Motion};
use tpc_core::profile::{G0Interpolation, MachineProfile};

/// A compiled dialect script.
pub struct Dialect {
    engine: Engine,
    ast: AST,
}

impl Dialect {
    /// Compile a dialect from Rhai source.
    pub fn from_source(src: &str) -> Result<Self, String> {
        let mut engine = Engine::new();
        engine.register_fn("fmt3", |v: f64| fmt_num(v, 3));
        engine.register_fn("fmt_int", |v: f64| format!("{:.0}", v.round()));
        engine.register_fn("fmt_feed", |v: f64| {
            if v.fract() == 0.0 {
                format!("{v:.0}")
            } else {
                fmt_num(v, 3)
            }
        });
        let ast = engine.compile(src).map_err(|e| format!("dialect script: {e}"))?;
        Ok(Dialect { engine, ast })
    }

    /// The built-in Centroid CNC12 dialect (`centroid.rhai`).
    pub fn centroid_cnc12() -> Self {
        Self::from_source(include_str!("../scripts/centroid.rhai"))
            .expect("centroid.rhai compiles")
    }

    fn call(&self, name: &str, args: Vec<Dynamic>) -> Result<Vec<String>, String> {
        let mut scope = Scope::new();
        let out: String = self
            .engine
            .call_fn(&mut scope, &self.ast, name, args)
            .map_err(|e| format!("dialect function {name}: {e}"))?;
        Ok(out.split('\n').map(|s| s.to_string()).collect())
    }
}

/// Format a number with `dp` decimals. Values that round to zero print as 0.
fn fmt_num(v: f64, dp: usize) -> String {
    let eps = 0.5 * 10f64.powi(-(dp as i32));
    let v = if v.abs() < eps { 0.0 } else { v };
    format!("{v:.dp$}")
}

fn opt(v: Option<f64>) -> Dynamic {
    match v {
        Some(x) => Dynamic::from(x),
        None => Dynamic::UNIT,
    }
}

const TOL: f64 = 1e-9;

struct Emitter<'a> {
    dialect: &'a Dialect,
    profile: &'a MachineProfile,
    /// Modal position. NaN where undefined.
    pos: [f64; 3],
    /// Modal feed, mm/min.
    feed: Option<f64>,
    lines: Vec<String>,
}

impl<'a> Emitter<'a> {
    fn push(&mut self, lines: Vec<String>) {
        self.lines.extend(lines);
    }

    fn changed(&self, pos: [f64; 3]) -> [Option<f64>; 3] {
        let mut out = [None, None, None];
        for k in 0..3 {
            if !pos[k].is_nan() && (self.pos[k].is_nan() || (self.pos[k] - pos[k]).abs() > TOL) {
                out[k] = Some(pos[k]);
            }
        }
        out
    }

    fn set_pos(&mut self, pos: [f64; 3]) {
        for (dst, &v) in self.pos.iter_mut().zip(pos.iter()) {
            if !v.is_nan() {
                *dst = v;
            }
        }
    }

    fn feed_arg(&mut self, f: f64) -> Dynamic {
        if self.feed.is_none_or(|m| (m - f).abs() > TOL) {
            self.feed = Some(f);
            Dynamic::from(f)
        } else {
            Dynamic::UNIT
        }
    }

    fn rapid_words(&mut self, target: [f64; 3]) -> Result<(), String> {
        let c = self.changed(target);
        if c.iter().all(|v| v.is_none()) {
            return Ok(());
        }
        let args = vec![opt(c[0]), opt(c[1]), opt(c[2])];
        let lines = self.dialect.call("rapid", args)?;
        self.set_pos(target);
        self.push(lines);
        Ok(())
    }

    fn rapid(&mut self, target: [f64; 3]) -> Result<(), String> {
        match self.profile.g0_interpolation {
            G0Interpolation::Linear => self.rapid_words(target),
            G0Interpolation::PerAxis => {
                let clear = self
                    .profile
                    .clearance_z
                    .ok_or("g0_interpolation per_axis needs clearance_z in the profile")?;
                let xy = [target[0], target[1], f64::NAN];
                let xy_changed = self.changed(xy).iter().any(|v| v.is_some());
                let z_changed = !target[2].is_nan() && self.changed([f64::NAN, f64::NAN, target[2]])[2].is_some();
                if !xy_changed && !z_changed {
                    return Ok(());
                }
                // A move with no XY change has nothing to clear: it is one Z move.
                // Centroid's G0 description (GandMcodes, G00 and the G28 note) and
                // the CNC12 mill manual (10.7.1) treat Z as its own move.
                if !xy_changed {
                    return self.rapid_words([f64::NAN, f64::NAN, target[2]]);
                }
                // Spec 7.1: Z to clearance, then XY at clearance, then Z to target.
                if self.pos[2].is_nan() || (self.pos[2] - clear).abs() > TOL {
                    self.rapid_words([f64::NAN, f64::NAN, clear])?;
                }
                if xy_changed {
                    self.rapid_words(xy)?;
                }
                if (target[2] - clear).abs() > TOL {
                    self.rapid_words([f64::NAN, f64::NAN, target[2]])?;
                }
                Ok(())
            }
        }
    }

    fn linear(&mut self, target: [f64; 3], feed: f64) -> Result<(), String> {
        let c = self.changed(target);
        let f_changed = self.feed.is_none_or(|m| (m - feed).abs() > TOL);
        if c.iter().all(|v| v.is_none()) && !f_changed {
            return Ok(());
        }
        let f = self.feed_arg(feed);
        let args = vec![opt(c[0]), opt(c[1]), opt(c[2]), f];
        let lines = self.dialect.call("linear", args)?;
        self.set_pos(target);
        self.push(lines);
        Ok(())
    }

    fn arc(&mut self, target: [f64; 3], cw: bool, center: [f64; 3], feed: f64) -> Result<(), String> {
        if self.pos[0].is_nan() || self.pos[1].is_nan() {
            return Err("arc before the start point is defined".into());
        }
        let i = center[0] - self.pos[0];
        let j = center[1] - self.pos[1];
        let c = self.changed(target);
        let f = self.feed_arg(feed);
        // X and Y are always written on an arc. Z only when it changes.
        let args = vec![
            Dynamic::from(cw),
            Dynamic::from(target[0]),
            Dynamic::from(target[1]),
            opt(c[2]),
            Dynamic::from(i),
            Dynamic::from(j),
            f,
        ];
        let lines = self.dialect.call("arc", args)?;
        self.set_pos(target);
        self.push(lines);
        Ok(())
    }

    fn cycle(&mut self, kind: CycleKind, xy: [f64; 2], r: f64, z_bottom: f64, peck: Option<f64>, feed: f64) -> Result<(), String> {
        let name = match kind {
            CycleKind::G81 => "G81",
            CycleKind::G83 => "G83",
        };
        let f = Dynamic::from(feed);
        self.feed = Some(feed);
        let args = vec![
            Dynamic::from(name.to_string()),
            Dynamic::from(xy[0]),
            Dynamic::from(xy[1]),
            Dynamic::from(z_bottom),
            Dynamic::from(r),
            opt(peck),
            f,
        ];
        let lines = self.dialect.call("drill", args)?;
        // G98 returns Z to the initial point. The emitter does not rely on that: see CycleOff.
        self.pos[0] = xy[0];
        self.pos[1] = xy[1];
        self.push(lines);
        Ok(())
    }
}

/// Turn an event stream into G-code lines for `profile` and `dialect`.
pub fn emit(events: &[Event], profile: &MachineProfile, dialect: &Dialect) -> Result<Vec<String>, String> {
    let mut e = Emitter {
        dialect,
        profile,
        pos: [f64::NAN; 3],
        feed: None,
        lines: Vec::new(),
    };
    for ev in events {
        match ev {
            Event::ProgramStart { clearance_z, work_offset, .. } => {
                let args = vec![Dynamic::from(*clearance_z), Dynamic::from(*work_offset as f64)];
                let lines = dialect.call("program_start", args)?;
                e.pos = [f64::NAN; 3];
                e.pos[2] = *clearance_z;
                e.push(lines);
            }
            Event::WorkOffset { number, .. } => {
                let lines = dialect.call("work_offset", vec![Dynamic::from(*number as f64)])?;
                // The modal position is in the old frame. Every axis is written by the next move.
                e.pos = [f64::NAN; 3];
                e.push(lines);
            }
            Event::Point(ClPoint { pos, motion, feed, .. }) => {
                let f = match feed {
                    FeedMode::UnitsPerMin(f) => *f,
                };
                match motion {
                    Motion::Rapid => e.rapid(*pos)?,
                    Motion::Linear => e.linear(*pos, f)?,
                    Motion::Arc { cw, center, .. } => e.arc(*pos, *cw, *center, f)?,
                    Motion::Cycle(c) => {
                        e.cycle(c.kind, c.xy, c.r_plane, c.z_bottom, c.peck, c.feed)?;
                    }
                }
            }
            Event::CycleOff => {
                let lines = dialect.call("cycle_off", vec![])?;
                // G98 returns Z to the initial level, which the planner's rapid to clearance
                // already matches. The program writes that rapid anyway (spec 7.1, D-27), so
                // the modal Z is forgotten and the next rapid writes its Z.
                e.pos[2] = f64::NAN;
                e.push(lines);
            }
            Event::ToolChange { number } => {
                let lines = dialect.call("tool_change", vec![Dynamic::from(*number as f64)])?;
                e.push(lines);
            }
            Event::SpindleOn { rpm } => {
                let lines = dialect.call("spindle_on", vec![Dynamic::from(*rpm)])?;
                e.push(lines);
            }
            Event::SpindleOff => {
                let lines = dialect.call("spindle_off", vec![])?;
                e.push(lines);
            }
            Event::CoolantOn => {
                let lines = dialect.call("coolant_on", vec![])?;
                e.push(lines);
            }
            Event::CoolantOff => {
                let lines = dialect.call("coolant_off", vec![])?;
                e.push(lines);
            }
            Event::ProgramEnd => {
                let lines = dialect.call("program_end", vec![])?;
                e.push(lines);
            }
        }
    }
    Ok(e.lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpc_core::ir::{CannedCycle, ClPoint, CycleKind, FeedMode, Motion};
    use tpc_core::profile::G0Interpolation;

    fn rapid(x: f64, y: f64, z: f64) -> Event {
        Event::Point(ClPoint {
            setup: "S1".into(),
            pos: [x, y, z],
            a_deg: None,
            motion: Motion::Rapid,
            feed: FeedMode::UnitsPerMin(0.0),
            op: "OP".into(),
        })
    }

    #[test]
    fn per_axis_rapid_is_z_clearance_then_xy_then_z_target() {
        let profile = MachineProfile {
            dialect: "centroid.rhai".into(),
            g0_interpolation: G0Interpolation::PerAxis,
            clearance_z: Some(25.0),
            z_max_mm: None,
            rapid_feed: None,
            max_spindle_rpm: None,
            max_feed_mm_min: None,
            name: None,
            retract_style: None,
            travel_mm: None,
            home_mm: None,
            spindle_nose: None,
            a_axis: None,
            rotary_center_mm: None,
            retract_margin_mm: None,
            flute_margin_mm: None,
            angle_tolerance_deg: None,
            grid_mm: None,
            units: "mm".into(),
            allowed_strategies: tpc_core::strategy::s1_strategy_ids(),
            extra: Default::default(),
        };
        let events = vec![
            Event::ProgramStart { clearance_z: 25.0, work_offset: 1, origin: [0.0; 3] },
            rapid(0.0, 0.0, 5.0),
            Event::WorkOffset { number: 2, origin: [0.0; 3] },
            rapid(10.0, 0.0, 5.0),
        ];
        let lines = emit(&events, &profile, &Dialect::centroid_cnc12()).unwrap();
        assert_eq!(&lines[..5], &["G21 G90 G17 G94", "G54", "G0 Z25.000", "G0 X0.000 Y0.000", "G0 Z5.000"]);
        // The offset change is one word. The move after it writes X, Y and Z, since the modal
        // position is in the old frame.
        let at = lines.iter().position(|l| l == "G55").expect("G55 is written");
        let next = lines[at + 1..].join(" ");
        assert!(next.contains("X10.000") && next.contains("Y0.000") && next.contains("Z5.000"), "{next}");
    }
    #[test]
    fn a_rapid_after_a_cycle_writes_its_z_retract() {
        // The planner's rapid to clearance after a cycle is written even though G98 already
        // returned Z to clearance. Without this the program has no retract before M9.
        let profile = MachineProfile {
            dialect: "centroid.rhai".into(),
            g0_interpolation: G0Interpolation::PerAxis,
            clearance_z: Some(25.0),
            z_max_mm: None,
            rapid_feed: None,
            max_spindle_rpm: None,
            max_feed_mm_min: None,
            name: None,
            retract_style: None,
            travel_mm: None,
            home_mm: None,
            spindle_nose: None,
            a_axis: None,
            rotary_center_mm: None,
            retract_margin_mm: None,
            flute_margin_mm: None,
            angle_tolerance_deg: None,
            grid_mm: None,
            units: "mm".into(),
            allowed_strategies: tpc_core::strategy::s1_strategy_ids(),
            extra: Default::default(),
        };
        let cycle = Event::Point(ClPoint {
            setup: "S1".into(),
            pos: [0.0, 0.0, -8.0],
            a_deg: None,
            motion: Motion::Cycle(CannedCycle {
                kind: CycleKind::G81,
                xy: [0.0, 0.0],
                r_plane: 5.0,
                z_bottom: -8.0,
                peck: None,
                feed: 150.0,
            }),
            feed: FeedMode::UnitsPerMin(150.0),
            op: "OP".into(),
        });
        let events = vec![
            Event::ProgramStart { clearance_z: 25.0, work_offset: 1, origin: [0.0; 3] },
            rapid(0.0, 0.0, 25.0),
            cycle,
            Event::CycleOff,
            rapid(0.0, 0.0, 25.0),
        ];
        let lines = emit(&events, &profile, &Dialect::centroid_cnc12()).unwrap();
        assert_eq!(lines.last().map(String::as_str), Some("G0 Z25.000"), "{lines:?}");
        assert_eq!(lines[lines.len() - 2], "G80", "{lines:?}");
    }

    #[test]
    fn per_axis_z_only_rapid_is_one_move() {
        // No XY change means nothing to clear, so the move is a single Z move
        // (Centroid G0 convention; see the emitter comment).
        let profile = MachineProfile {
            dialect: "centroid.rhai".into(),
            g0_interpolation: G0Interpolation::PerAxis,
            clearance_z: Some(25.0),
            z_max_mm: None,
            rapid_feed: None,
            max_spindle_rpm: None,
            max_feed_mm_min: None,
            name: None,
            retract_style: None,
            travel_mm: None,
            home_mm: None,
            spindle_nose: None,
            a_axis: None,
            rotary_center_mm: None,
            retract_margin_mm: None,
            flute_margin_mm: None,
            angle_tolerance_deg: None,
            grid_mm: None,
            units: "mm".into(),
            allowed_strategies: tpc_core::strategy::s1_strategy_ids(),
            extra: Default::default(),
        };
        let events = vec![
            Event::ProgramStart { clearance_z: 25.0, work_offset: 1, origin: [0.0; 3] },
            rapid(0.0, 0.0, 5.0),
            rapid(0.0, 0.0, -2.0),
            rapid(0.0, 0.0, 5.0),
        ];
        let lines = emit(&events, &profile, &Dialect::centroid_cnc12()).unwrap();
        assert_eq!(
            lines,
            vec![
                "G21 G90 G17 G94",
                "G54",
                "G0 Z25.000",
                "G0 X0.000 Y0.000",
                "G0 Z5.000",
                "G0 Z-2.000",
                "G0 Z5.000",
            ]
        );
    }
}
