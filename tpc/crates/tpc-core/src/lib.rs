//! ToolpathCraft core contracts (spec Section 4): the cutter-location IR, the
//! native tool library, the machine profile, the project file, and the planner
//! that turns a project into a program event stream. Units are mm.

pub mod adaptive;
pub mod bore;
pub mod command;
pub mod container;
pub mod import;
pub mod ir;
pub mod plan;
pub mod preview;
pub mod strategy;
pub mod trochoid;
pub mod profile;
pub mod project;
pub mod session;
pub mod stock;
pub mod tool;
pub mod toolpath;
pub mod update;
pub mod userdir;
