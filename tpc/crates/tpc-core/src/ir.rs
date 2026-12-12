//! Cutter-location IR (spec 4.1) and the program event stream.
//!
//! The planner produces `Event`s. Each `Event::Point` is a cutter location.
//! The others are machine state changes (tool change, spindle, coolant,
//! cycle cancel). The post-processor (`tpc-post`) formats the stream, and the
//! viewport draws it.

/// A `NaN` coordinate means "not yet defined" (for example, Z before the first
/// XY move of a program). The emitter writes only axes that are defined and
/// changed.
pub const UNDEFINED: f64 = f64::NAN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plane {
    Xy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleKind {
    G81,
    G83,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CannedCycle {
    pub kind: CycleKind,
    pub xy: [f64; 2],
    /// R plane (WCS Z).
    pub r_plane: f64,
    /// Final depth (WCS Z).
    pub z_bottom: f64,
    /// Peck depth for G83.
    pub peck: Option<f64>,
    /// Feed, mm/min.
    pub feed: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Motion {
    Rapid,
    Linear,
    /// Arc ending at the point's `pos`. The start is the previous point.
    /// `center` is absolute in WCS. Emitters convert it to I/J relative to the start.
    Arc {
        plane: Plane,
        cw: bool,
        center: [f64; 3],
        radius: f64,
    },
    Cycle(CannedCycle),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FeedMode {
    /// G94, mm/min.
    UnitsPerMin(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClPoint {
    pub setup: String,
    /// Tool tip in the setup WCS, mm.
    pub pos: [f64; 3],
    /// Rotary A coordinate in degrees. `None` for 3-axis (S3+).
    pub a_deg: Option<f64>,
    pub motion: Motion,
    pub feed: FeedMode,
    pub op: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Start of program. Clearance Z is the first safe height.
    ProgramStart { clearance_z: f64 },
    Point(ClPoint),
    /// G80: cancel the active canned cycle.
    CycleOff,
    /// Tool change to the control's tool `number`. The H offset uses the same number.
    ToolChange { number: u32 },
    /// Spindle on, clockwise (M3), at `rpm`.
    SpindleOn { rpm: f64 },
    SpindleOff,
    CoolantOn,
    CoolantOff,
    ProgramEnd,
}
