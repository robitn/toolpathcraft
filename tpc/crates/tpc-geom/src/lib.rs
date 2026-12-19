//! M0 feasibility spike: OCCT (via `cadrum`) STEP load, geometry checks, and
//! display tessellation. Units are mm throughout.
//!
//! Tessellation output is for display only. It is never used for collision or
//! gouge checks (spec Section 5.1).

pub mod edges;
pub mod faces;
pub mod offset;

pub use cadrum::{DVec3, Solid};
use cadrum::{Mesh, Step, Tessellation};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub type GeomResult<T> = Result<T, Box<dyn std::error::Error>>;

/// A length unit named in a STEP file's geometry context (spec 5.1). The solids are always
/// returned in mm. This says what the file declared, so the UI can show it in that unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredUnit {
    Millimetre,
    Centimetre,
    Metre,
    Inch,
    /// Any other named unit, as the file spells it (for example `FOOT`).
    Other(String),
}

/// A STEP file as read: the solids in mm, and the length unit the file declares.
#[derive(Debug)]
pub struct StepFile {
    pub solids: Vec<Solid>,
    /// `None` when the geometry context declares no length unit.
    pub declared_unit: Option<DeclaredUnit>,
}

/// Read every solid from STEP bytes, in mm. OCCT converts the file's length unit to mm on
/// read. The declared unit is reported alongside (spec 5.1, 11.1 I3). Data with no solid is an
/// error (spec 6.1).
pub fn read_step_bytes(bytes: &[u8]) -> GeomResult<StepFile> {
    let declared_unit = declared_unit_from_text(&String::from_utf8_lossy(bytes))?;
    let mut reader = BufReader::new(bytes);
    let step = Step { unit: cadrum::Unit::Millimeter, ..Default::default() };
    let solids = Solid::read_step(&mut reader, step)?;
    if solids.is_empty() {
        return Err("the STEP data contains no solid".into());
    }
    Ok(StepFile { solids, declared_unit })
}

/// Read every solid from a STEP file. See [`read_step_bytes`].
pub fn read_step_file(path: &Path) -> GeomResult<StepFile> {
    read_step_bytes(&std::fs::read(path)?)
}

/// Split STEP DATA text into entity statements, at each `;` outside a quoted string.
fn step_statements(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_string = false;
    for (i, c) in text.char_indices() {
        match c {
            // A doubled quote inside a string toggles twice, so the state stays right.
            '\'' => in_string = !in_string,
            ';' if !in_string => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out
}

/// The entity body without whitespace and without string literals. Keywords and `#n`
/// references are then found whatever the layout, and a `#` inside a string is not a reference.
fn code_of(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut in_string = false;
    for c in body.chars() {
        match c {
            '\'' => in_string = !in_string,
            c if in_string || c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out
}

/// The `#n` references in entity code (see [`code_of`]).
fn refs_in(code: &str) -> Vec<u32> {
    code.split('#')
        .skip(1)
        .filter_map(|s| {
            let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        })
        .collect()
}

/// The first quoted string in `s`.
fn quoted(s: &str) -> Option<&str> {
    let start = s.find('\'')? + 1;
    let len = s[start..].find('\'')?;
    Some(&s[start..start + len])
}

/// The length unit of one `LENGTH_UNIT()` entity body.
fn length_unit(body: &str) -> Result<DeclaredUnit, String> {
    let code = code_of(body);
    let name = if code.contains("CONVERSION_BASED_UNIT(") {
        let i = body.find("CONVERSION_BASED_UNIT").ok_or("CONVERSION_BASED_UNIT not found")?;
        quoted(&body[i..]).ok_or("CONVERSION_BASED_UNIT without a name")?.to_ascii_uppercase()
    } else if let Some(i) = code.find("SI_UNIT(") {
        let args = &code[i + "SI_UNIT(".len()..];
        let args = &args[..args.find(')').ok_or("SI_UNIT without a closing parenthesis")?];
        let mut parts = args.split(',');
        let prefix = parts.next().unwrap_or("");
        let name = parts.next().ok_or("SI_UNIT without a name")?;
        let prefix = if prefix == "$" { "" } else { prefix.trim_matches('.') };
        format!("{prefix}{}", name.trim_matches('.'))
    } else {
        return Err("LENGTH_UNIT without a named or SI unit".into());
    };
    Ok(match name.as_str() {
        "INCH" => DeclaredUnit::Inch,
        "MILLIMETRE" => DeclaredUnit::Millimetre,
        "CENTIMETRE" => DeclaredUnit::Centimetre,
        "METRE" => DeclaredUnit::Metre,
        _ => DeclaredUnit::Other(name),
    })
}

/// The length unit the STEP text declares. It is the `LENGTH_UNIT` that the
/// `GLOBAL_UNIT_ASSIGNED_CONTEXT` refers to. Other length units in the file are not used.
/// Two different units in that context are refused.
fn declared_unit_from_text(text: &str) -> Result<Option<DeclaredUnit>, String> {
    let mut entities: HashMap<u32, String> = HashMap::new();
    let mut global_refs: BTreeSet<u32> = BTreeSet::new();
    for stmt in step_statements(text) {
        let Some((id, body)) = stmt.trim().strip_prefix('#').and_then(|r| r.split_once('=')) else {
            continue;
        };
        let Ok(id) = id.trim().parse::<u32>() else {
            continue;
        };
        let body = body.to_string();
        let code = code_of(&body);
        if code.contains("GLOBAL_UNIT_ASSIGNED_CONTEXT(") {
            global_refs.extend(refs_in(&code));
        }
        entities.insert(id, body);
    }

    let mut found: Vec<DeclaredUnit> = Vec::new();
    for id in global_refs {
        let body = entities
            .get(&id)
            .ok_or_else(|| format!("the unit context refers to #{id}, which is not in the file"))?;
        if !code_of(body).contains("LENGTH_UNIT()") {
            continue;
        }
        let unit = length_unit(body)?;
        if !found.contains(&unit) {
            found.push(unit);
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.pop()),
        _ => Err(format!("the file declares more than one length unit: {found:?}")),
    }
}

/// Write solids to a STEP file in mm.
pub fn write_step_file(solids: &[Solid], path: &Path) -> GeomResult<()> {
    let mut file = File::create(path)?;
    Solid::write_step(solids, &mut file, Step::default())?;
    Ok(())
}

/// Triangle mesh for display only.
pub fn tessellate_display(solids: &[Solid]) -> GeomResult<Mesh> {
    Ok(Solid::mesh(solids, Tessellation::default())?)
}

/// Axis-aligned bounding box as `[min, max]`.
pub fn bounds(solids: &[Solid]) -> [DVec3; 2] {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for s in solids {
        let [a, b] = s.bounding_box();
        min = min.min(a);
        max = max.max(b);
    }
    [min, max]
}

/// M0 test part, in mm:
/// * block 60 × 40 × 20, corners (−30, −20, 0) to (30, 20, 20)
/// * through hole Ø6.6 at the origin
/// * boss Ø10, 10 mm tall, on the top face at x = 15
pub fn m0_test_part() -> GeomResult<Vec<Solid>> {
    let block = Solid::cube(DVec3::new(-30.0, -20.0, 0.0), DVec3::new(30.0, 20.0, 20.0));
    let hole = Solid::cylinder(3.3, DVec3::Z * 30.0).translate(DVec3::new(0.0, 0.0, -5.0));
    let boss = Solid::cylinder(5.0, DVec3::Z * 10.0).translate(DVec3::new(15.0, 0.0, 20.0));

    let cut = (&block - &hole).build()?;
    let part = (&cut + &boss).build()?;
    Ok(vec![part])
}

/// Expected volume of [`m0_test_part`] in mm³, from closed-form formulas.
pub fn m0_expected_volume() -> f64 {
    let block = 60.0 * 40.0 * 20.0;
    let hole = std::f64::consts::PI * 3.3 * 3.3 * 20.0;
    let boss = std::f64::consts::PI * 5.0 * 5.0 * 10.0;
    block - hole + boss
}

/// Stand-in F1 part, in mm, built from F1.md. It is not the owner's F1 model (spec 11.1 F5 is
/// still to come). WCS origin at the top-face centre, Z up: stock from (−30, −20, −20) to
/// (30, 20, 0).
/// * Outside the R5 40 × 30 boss, the stock is cut down to Z −4 (the OP02 contour).
/// * Pocket 30 × 20 from Z 0 to −4, with a Ø6 island standing to Z 0 (OP01).
/// * Two Ø3.3 holes, 4 mm deep, in the flange at Z −4, at x = ±26 (OP03, OP04).
///
/// The F1 fixtures for F4 (spec 11.1). `Base` is the stand-in part. The others change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F1Fixture {
    Base,
    /// The pocket wall at +X moved 2 mm inward, so the pocket shrinks to X 13 (F4 case b).
    PocketWallMoved,
    /// The pocket wall at +X moved 2 mm outward, to X 17. Not an F4 case: it documents the
    /// limit of check 2, because the outline corners still land on the longer pocket edges.
    PocketWallMovedOut,
    /// The whole part moved 3 mm in +Y, in the model frame (F4 case c).
    Shifted,
    /// The stock bottom raised to Z −6, which cuts away the drill bottoms at Z −8 (F4 case d).
    ShallowBottom,
}

/// Build an F1 fixture part, in mm.
pub fn f1_fixture_part(fixture: F1Fixture) -> GeomResult<Vec<Solid>> {
    let z_floor = -4.0;
    let stock = Solid::cube(DVec3::new(-30.0, -20.0, -20.0), DVec3::new(30.0, 20.0, 0.0));

    // The R5 boss: two boxes and four corner cylinders, from the floor to above the top.
    let mut boss = (&Solid::cube(DVec3::new(-20.0, -10.0, z_floor), DVec3::new(20.0, 10.0, 1.0))
        + &Solid::cube(DVec3::new(-15.0, -15.0, z_floor), DVec3::new(15.0, 15.0, 1.0)))
        .build()?;
    for (x, y) in [(15.0, 10.0), (-15.0, 10.0), (15.0, -10.0), (-15.0, -10.0)] {
        let corner = Solid::cylinder(5.0, DVec3::Z * 5.0).translate(DVec3::new(x, y, z_floor));
        boss = (&boss + &corner).build()?;
    }
    let frame = Solid::cube(DVec3::new(-31.0, -21.0, z_floor), DVec3::new(31.0, 21.0, 1.0));
    let outside = (&frame - &boss).build()?;
    let flange = (&stock - &outside).build()?;

    let pocket_x = match fixture {
        F1Fixture::PocketWallMoved => 13.0,
        F1Fixture::PocketWallMovedOut => 17.0,
        _ => 15.0,
    };
    let pocket = Solid::cube(DVec3::new(-15.0, -10.0, z_floor), DVec3::new(pocket_x, 10.0, 1.0));
    let cut = (&flange - &pocket).build()?;
    let island = Solid::cylinder(3.0, DVec3::Z * 4.0).translate(DVec3::new(0.0, 0.0, z_floor));
    let mut part = (&cut + &island).build()?;

    for x in [26.0, -26.0] {
        let hole = Solid::cylinder(1.65, DVec3::Z * 5.0).translate(DVec3::new(x, 0.0, -8.0));
        part = (&part - &hole).build()?;
    }
    let part = match fixture {
        F1Fixture::Shifted => part.translate(DVec3::new(0.0, 3.0, 0.0)),
        F1Fixture::ShallowBottom => {
            let below = Solid::cube(DVec3::new(-31.0, -21.0, -21.0), DVec3::new(31.0, 21.0, -6.0));
            (&part - &below).build()?
        }
        F1Fixture::Base | F1Fixture::PocketWallMoved | F1Fixture::PocketWallMovedOut => part,
    };
    Ok(vec![part])
}

/// The F1 stand-in part: the `Base` fixture.
pub fn f1_standin_part() -> GeomResult<Vec<Solid>> {
    f1_fixture_part(F1Fixture::Base)
}

/// Distance from `p` to the nearest edge of the solids, in mm.
pub fn distance_to_edges(solids: &[Solid], p: DVec3) -> f64 {
    solids
        .iter()
        .flat_map(|s| s.iter_edge())
        .map(|e| (e.project(p).0 - p).length())
        .fold(f64::INFINITY, f64::min)
}

/// Distance in the XY plane from `(x, y)` to the nearest edge of the solids, wherever the edge is
/// in Z, in mm. A loop picked on any edge of a part has the same XY outline, so the check on its
/// vertices does not depend on the height of the edge it was picked on (spec 4.6 check 2).
///
/// For each edge the sampled polyline gives the height at which it is nearest in XY. The exact
/// projection at that height then gives a point that lies on the edge, so the result is never
/// smaller than the true distance.
pub fn distance_to_edges_xy(solids: &[Solid], x: f64, y: f64) -> f64 {
    solids
        .iter()
        .flat_map(|s| s.iter_edge())
        .filter_map(|e| {
            let pts = e.approximation_segments(Tessellation::default());
            let z = nearest_z_in_xy(&pts, x, y)?;
            let q = e.project(DVec3::new(x, y, z)).0;
            Some((q.x - x).hypot(q.y - y))
        })
        .fold(f64::INFINITY, f64::min)
}

/// The Z of the point on the polyline that is nearest `(x, y)` in the XY plane, or `None` for an
/// empty polyline.
fn nearest_z_in_xy(pts: &[DVec3], x: f64, y: f64) -> Option<f64> {
    if pts.len() < 2 {
        return pts.first().map(|p| p.z);
    }
    let mut best: Option<(f64, f64)> = None;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (abx, aby) = (b.x - a.x, b.y - a.y);
        let len2 = abx * abx + aby * aby;
        let t = if len2 > 0.0 { (((x - a.x) * abx + (y - a.y) * aby) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let d = (a.x + abx * t - x).hypot(a.y + aby * t - y);
        let z = a.z + (b.z - a.z) * t;
        if best.map_or(true, |(bd, _)| d < bd) {
            best = Some((d, z));
        }
    }
    best.map(|(_, z)| z)
}

/// A circular edge: its centre and radius. The edge may be a full circle or an arc of one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircleEdge {
    pub centre: DVec3,
    pub radius: f64,
}

/// The circular edges of the solids. An edge is circular when every sampled point on it is
/// the same distance from the centre found through three of its points.
pub fn circle_edges(solids: &[Solid]) -> Vec<CircleEdge> {
    solids
        .iter()
        .flat_map(|s| s.iter_edge())
        .filter_map(|edge| circle_of(&edge.approximation_segments(Tessellation::default())))
        .collect()
}

/// The circle that the sampled points of one edge lie on, or `None` when they do not all lie on
/// one circle (a line, or a curve that is not circular).
pub(crate) fn circle_of(pts: &[DVec3]) -> Option<CircleEdge> {
    if pts.len() < 4 {
        return None;
    }
    let n = pts.len() - 1;
    let (centre, radius) = circumcircle(pts[0], pts[n / 3], pts[2 * n / 3])?;
    pts.iter()
        .all(|p| ((*p - centre).length() - radius).abs() < 1e-4)
        .then_some(CircleEdge { centre, radius })
}

/// Centre and radius of the circle through three points, or `None` if they are collinear.
fn circumcircle(a: DVec3, b: DVec3, c: DVec3) -> Option<(DVec3, f64)> {
    let ab = b - a;
    let ac = c - a;
    let (d, e, f) = (ab.dot(ab), ab.dot(ac), ac.dot(ac));
    let det = d * f - e * e;
    if det <= 1e-12 * d * f {
        return None;
    }
    let offset = ab * (f * (d - e) / (2.0 * det)) + ac * (d * (f - e) / (2.0 * det));
    Some((a + offset, offset.length()))
}

/// Expected volume of [`f1_standin_part`] in mm³, from closed-form formulas. The R5 corners
/// remove (4 − π) × 5² from the 40 × 30 area of the boss.
pub fn f1_standin_expected_volume() -> f64 {
    let pi = std::f64::consts::PI;
    let boss_area = 40.0 * 30.0 - (4.0 - pi) * 5.0 * 5.0;
    let outside = (60.0 * 40.0 - boss_area) * 4.0;
    let pocket = (30.0 * 20.0 - pi * 3.0 * 3.0) * 4.0;
    let holes = 2.0 * pi * 1.65 * 1.65 * 4.0;
    60.0 * 40.0 * 20.0 - outside - pocket - holes
}

#[cfg(test)]
mod f1_standin_tests {
    use super::*;

    #[test]
    fn f1_standin_matches_the_closed_form_volume() {
        let part = f1_standin_part().expect("build F1 stand-in");
        let volume: f64 = part.iter().map(|s| s.volume()).sum();
        let expected = f1_standin_expected_volume();
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "volume {volume:.4} mm3, expected {expected:.4} mm3");
    }

    #[test]
    fn pocket_wall_moved_adds_two_mm_of_wall_volume() {
        let total = |f| -> f64 { f1_fixture_part(f).unwrap().iter().map(|s| s.volume()).sum() };
        // The pocket shrinks 2 mm in X, over its 20 mm length and 4 mm depth: 160 mm3 of wall.
        let added = total(F1Fixture::PocketWallMoved) - total(F1Fixture::Base);
        assert!((added - 160.0).abs() < 1e-3, "added {added} mm3, expected 160");
    }

    #[test]
    fn pocket_wall_moved_out_removes_two_mm_of_wall_volume() {
        let total = |f| -> f64 { f1_fixture_part(f).unwrap().iter().map(|s| s.volume()).sum() };
        let removed = total(F1Fixture::Base) - total(F1Fixture::PocketWallMovedOut);
        assert!((removed - 160.0).abs() < 1e-3, "removed {removed} mm3, expected 160");
    }

    #[test]
    fn shifted_fixture_moves_three_mm_in_y() {
        let part = f1_fixture_part(F1Fixture::Shifted).unwrap();
        let [min, max] = bounds(&part);
        assert!((min - DVec3::new(-30.0, -17.0, -20.0)).abs().max_element() < 1e-6, "min {min:?}");
        assert!((max - DVec3::new(30.0, 23.0, 0.0)).abs().max_element() < 1e-6, "max {max:?}");
    }

    #[test]
    fn shallow_bottom_fixture_starts_six_mm_down_the_stock_top_is_unchanged() {
        let part = f1_fixture_part(F1Fixture::ShallowBottom).unwrap();
        let [min, max] = bounds(&part);
        assert!((min.z + 6.0).abs() < 1e-6, "min z {}", min.z);
        assert!(max.z.abs() < 1e-6, "max z {}", max.z);
    }

    #[test]
    fn distance_to_edges_is_zero_on_the_pocket_corner_and_0_011_past_it() {
        let part = f1_standin_part().unwrap();
        assert!(distance_to_edges(&part, DVec3::new(15.0, 10.0, 0.0)) < 1e-6);
        let d = distance_to_edges(&part, DVec3::new(15.0, 10.011, 0.0));
        assert!((d - 0.011).abs() < 1e-4, "distance {d}");
    }

    #[test]
    fn distance_to_edges_xy_ignores_the_height_of_the_edge() {
        let part = f1_standin_part().unwrap();
        // The pocket corner at (15, 10) is an edge at its own Z. In XY it matches at any height.
        assert!(distance_to_edges_xy(&part, 15.0, 10.0) < 1e-6);
        // A point 0.011 mm past it is 0.011 mm away in XY, as in the 3D test.
        let d = distance_to_edges_xy(&part, 15.0, 10.011);
        assert!((d - 0.011).abs() < 1e-4, "distance {d}");
        // The outer wall of the stand-in is a vertical line at x = 30: any point on it is on an edge.
        assert!(distance_to_edges_xy(&part, 30.0, 20.0) < 1e-6);
        // A point well off the part is far in XY.
        assert!(distance_to_edges_xy(&part, 60.0, 0.0) > 25.0);
    }

    #[test]
    fn circle_edges_find_the_drill_and_island_centres() {
        let part = f1_standin_part().unwrap();
        let circles = circle_edges(&part);
        let has = |centre: DVec3, radius: f64| {
            circles.iter().any(|c| (c.centre - centre).length() < 1e-6 && (c.radius - radius).abs() < 1e-6)
        };
        assert!(has(DVec3::new(26.0, 0.0, -4.0), 1.65), "drill circle at x = 26, Z -4");
        assert!(has(DVec3::new(0.0, 0.0, 0.0), 3.0), "island circle at the origin, Z 0");
    }

    #[test]
    fn f1_standin_fills_the_setup_stock() {
        // The F1 setup stockBox (project.json): min (-30, -20, -20), max (30, 20, 0).
        let part = f1_standin_part().expect("build F1 stand-in");
        let [min, max] = bounds(&part);
        assert!((min - DVec3::new(-30.0, -20.0, -20.0)).abs().max_element() < 1e-6, "min {min:?}");
        assert!((max - DVec3::new(30.0, 20.0, 0.0)).abs().max_element() < 1e-6, "max {max:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("tpc-m0-{}-{name}", std::process::id()))
    }

    #[test]
    fn test_part_volume_matches_closed_form() {
        let part = m0_test_part().expect("build test part");
        let volume: f64 = part.iter().map(|s| s.volume()).sum();
        let expected = m0_expected_volume();
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "volume {volume:.4} mm3, expected {expected:.4} mm3, rel err {rel:e}");
    }

    /// Spec 11.1 I3: a 2 × 1 × 0.5 in block with a 0.25 in through hole, declared in inches.
    /// The file is written in inches (the writer attaches the unit and converts no value), so
    /// the values in the file are inches. The reader must return mm.
    #[test]
    fn inch_file_reads_as_mm() {
        const IN: f64 = 25.4;
        let block = Solid::cube(DVec3::ZERO, DVec3::new(2.0, 1.0, 0.5));
        let hole = Solid::cylinder(0.125, DVec3::Z * 2.0).translate(DVec3::new(1.0, 0.5, -0.5));
        let part = (&block - &hole).build().expect("build inch block");
        let path = temp_path("inch.step");
        let mut file = File::create(&path).expect("create file");
        let step = Step { unit: cadrum::Unit::Inch, ..Default::default() };
        Solid::write_step(std::slice::from_ref(&part), &mut file, step).expect("write inch STEP");
        drop(file);

        let file = read_step_file(&path).expect("read inch STEP");
        let _ = std::fs::remove_file(&path);
        assert_eq!(file.declared_unit, Some(DeclaredUnit::Inch));
        let read = file.solids;

        let [min, max] = bounds(&read);
        let expect_size = DVec3::new(2.0 * IN, 1.0 * IN, 0.5 * IN);
        assert!(((max - min) - expect_size).abs().max_element() < 1e-6, "size {:?} mm, expected {expect_size:?}", max - min);

        let volume: f64 = read.iter().map(|s| s.volume()).sum();
        let hole_mm3 = std::f64::consts::PI * (0.125 * IN).powi(2) * 0.5 * IN;
        let expected = 2.0 * IN * 1.0 * IN * 0.5 * IN - hole_mm3;
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "volume {volume:.4} mm3, expected {expected:.4} mm3");
    }

    /// Write a cube of `side` in `unit` (the writer attaches the unit and converts no value).
    fn write_cube_in(unit: cadrum::Unit, side: f64, name: &str) -> std::path::PathBuf {
        let cube = Solid::cube(DVec3::ZERO, DVec3::splat(side));
        let path = temp_path(name);
        let mut file = File::create(&path).expect("create file");
        let step = Step { unit, ..Default::default() };
        Solid::write_step(std::slice::from_ref(&cube), &mut file, step).expect("write STEP");
        path
    }

    #[test]
    fn read_step_bytes_rejects_bytes_that_are_not_a_step_file() {
        assert!(read_step_bytes(b"this is not a STEP file").is_err());
    }

    #[test]
    fn read_step_bytes_gives_the_same_result_as_the_file_reader() {
        let path = write_cube_in(cadrum::Unit::Millimeter, 50.0, "bytes.step");
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let file = read_step_bytes(&bytes).expect("read STEP bytes");
        assert_eq!(file.declared_unit, Some(DeclaredUnit::Millimetre));
        assert_eq!(file.solids.len(), 1);
    }

    #[test]
    fn each_declared_unit_is_reported_and_solids_come_back_in_mm() {
        // (unit written, side in that unit, unit expected from the file, side in mm)
        let cases = [
            (cadrum::Unit::Millimeter, 50.0, DeclaredUnit::Millimetre, 50.0),
            (cadrum::Unit::Centimeter, 5.0, DeclaredUnit::Centimetre, 50.0),
            (cadrum::Unit::Meter, 0.05, DeclaredUnit::Metre, 50.0),
            (cadrum::Unit::Inch, 2.0, DeclaredUnit::Inch, 50.8),
        ];
        for (i, (unit, side, declared, mm)) in cases.into_iter().enumerate() {
            let path = write_cube_in(unit, side, &format!("unit-{i}.step"));
            let file = read_step_file(&path).expect("read STEP");
            let _ = std::fs::remove_file(&path);
            assert_eq!(file.declared_unit, Some(declared), "case {i}");
            let [min, max] = bounds(&file.solids);
            let size = (max - min).max_element();
            assert!((size - mm).abs() < 1e-6, "case {i}: side {size} mm, expected {mm} mm");
        }
    }

    #[test]
    fn no_global_unit_context_declares_no_unit() {
        let text = "#10=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n#11=(GEOMETRIC_REPRESENTATION_CONTEXT(3));";
        assert_eq!(declared_unit_from_text(text), Ok(None));
    }

    #[test]
    fn a_length_unit_outside_the_global_context_is_ignored() {
        // As in the Fusion AP214 fixture: an unused metre unit sits beside the millimetre one.
        let text = "#12=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));\n\
                    #10=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
                    #11=(GLOBAL_UNIT_ASSIGNED_CONTEXT((#10))REPRESENTATION_CONTEXT('','3D'));";
        assert_eq!(declared_unit_from_text(text), Ok(Some(DeclaredUnit::Millimetre)));
    }

    #[test]
    fn a_named_conversion_unit_is_reported_by_its_name() {
        let text = "#10=(CONVERSION_BASED_UNIT('FOOT',#20)LENGTH_UNIT()NAMED_UNIT(#21));\n\
                    #22=(NAMED_UNIT(*)SOLID_ANGLE_UNIT());\n\
                    #11=(GLOBAL_UNIT_ASSIGNED_CONTEXT((#10,#22))REPRESENTATION_CONTEXT('','3D'));";
        assert_eq!(declared_unit_from_text(text), Ok(Some(DeclaredUnit::Other("FOOT".into()))));
    }

    #[test]
    fn two_different_length_units_in_the_global_context_are_refused() {
        let text = "#10=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
                    #12=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));\n\
                    #11=(GLOBAL_UNIT_ASSIGNED_CONTEXT((#10,#12))REPRESENTATION_CONTEXT('','3D'));";
        assert!(declared_unit_from_text(text).unwrap_err().contains("more than one length unit"));
    }

    #[test]
    fn a_semicolon_inside_a_string_does_not_end_an_entity() {
        let text = "#10=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
                    #11=(GLOBAL_UNIT_ASSIGNED_CONTEXT((#10))REPRESENTATION_CONTEXT('a;b','3D'));";
        assert_eq!(declared_unit_from_text(text), Ok(Some(DeclaredUnit::Millimetre)));
    }

    #[test]
    fn step_round_trip_preserves_volume() {
        let part = m0_test_part().expect("build test part");
        let path = temp_path("roundtrip.step");
        write_step_file(&part, &path).expect("write STEP");
        let read = read_step_file(&path).expect("read STEP").solids;
        let _ = std::fs::remove_file(&path);

        assert_eq!(read.len(), part.len(), "solid count changed on round trip");
        let volume: f64 = read.iter().map(|s| s.volume()).sum();
        let expected = m0_expected_volume();
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "round-trip volume {volume:.4} mm3, expected {expected:.4} mm3");
    }

    #[test]
    fn step_round_trip_preserves_bounds() {
        let part = m0_test_part().expect("build test part");
        let path = temp_path("bounds.step");
        write_step_file(&part, &path).expect("write STEP");
        let read = read_step_file(&path).expect("read STEP").solids;
        let _ = std::fs::remove_file(&path);

        let [min, max] = bounds(&read);
        let tol = 1e-6;
        assert!((min - DVec3::new(-30.0, -20.0, 0.0)).abs().max_element() < tol, "min {min:?}");
        assert!((max - DVec3::new(30.0, 20.0, 30.0)).abs().max_element() < tol, "max {max:?}");
    }

    #[test]
    fn tessellation_is_nonempty_and_triangulated() {
        let part = m0_test_part().expect("build test part");
        let mesh = tessellate_display(&part).expect("tessellate");
        assert!(!mesh.vertices.is_empty(), "no vertices");
        assert_eq!(mesh.indices.len() % 3, 0, "index count is not a multiple of 3");
        assert_eq!(mesh.normals.len(), mesh.vertices.len(), "normal count differs from vertex count");
        let max_index = mesh.indices.iter().copied().max().unwrap_or(0);
        assert!(max_index < mesh.vertices.len(), "index out of range");
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;

    /// SolidCraft 0.60.2 export of the M0 block (see `tpc/testdata/`).
    /// It is AP242 with face names and a design-hash stamp.
    fn fixture_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/m0_block_v1.step")
    }

    fn ap214_fixture_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/z_axis_stepper_mount_ap214.step")
    }

    #[test]
    fn independent_fusion_ap214_export_reads_and_tessellates() {
        let solids = read_step_file(&ap214_fixture_path()).expect("read Z-Axis Stepper Mount AP214 export").solids;
        assert_eq!(solids.len(), 1, "expected one body");

        let [min, max] = bounds(&solids);
        for value in [min.x, min.y, min.z, max.x, max.y, max.z] {
            assert!(value.is_finite(), "bounds contain a non-finite value");
        }
        assert!(max.x > min.x, "empty X extent");
        assert!(max.y > min.y, "empty Y extent");
        assert!(max.z > min.z, "empty Z extent");

        let volume: f64 = solids.iter().map(|s| s.volume()).sum();
        assert!(volume.is_finite() && volume > 0.0, "invalid volume {volume}");

        let mesh = tessellate_display(&solids).expect("tessellate Z-Axis Stepper Mount");
        assert!(!mesh.vertices.is_empty(), "no vertices");
        assert_eq!(mesh.indices.len() % 3, 0, "index count is not a multiple of 3");
        assert!(!mesh.indices.is_empty(), "no triangles");
        let max_index = mesh.indices.iter().copied().max().unwrap_or(0);
        assert!(max_index < mesh.vertices.len(), "index out of range");
        println!(
            "AP214 verification: solids={}, volume={:.6}, bounds=[{:?}, {:?}], vertices={}, triangles={}, indices={}",
            solids.len(),
            volume,
            min,
            max,
            mesh.vertices.len(),
            mesh.indices.len() / 3,
            mesh.indices.len()
        );
    }

    #[test]
    fn solidcraft_ap242_export_reads_with_expected_volume_and_bounds() {
        let solids = read_step_file(&fixture_path()).expect("read SolidCraft export").solids;
        assert_eq!(solids.len(), 1, "expected one body");
        let volume: f64 = solids.iter().map(|s| s.volume()).sum();
        let expected = m0_expected_volume();
        let rel = (volume - expected).abs() / expected;
        assert!(rel < 1e-6, "volume {volume:.4} mm3, expected {expected:.4} mm3");

        let [min, max] = bounds(&solids);
        assert!((min - DVec3::new(-30.0, -20.0, 0.0)).abs().max_element() < 1e-6, "min {min:?}");
        assert!((max - DVec3::new(30.0, 20.0, 30.0)).abs().max_element() < 1e-6, "max {max:?}");
    }

    /// Fusion 360 export of the Z-Axis Motor Mount as AP242, copied from `Scrapbook/`.
    /// Read once by hand earlier: 92 × 24 × 92 mm, 137780.94 mm³, 65 faces.
    fn motor_ap242_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/z_axis_motor_ap242.step")
    }

    #[test]
    fn fusion_motor_ap242_export_reads_with_expected_volume_and_bounds() {
        let file = read_step_file(&motor_ap242_path()).expect("read Z-Axis Motor Mount AP242 export");
        let text = std::fs::read_to_string(motor_ap242_path()).expect("read the Motor Mount text");
        assert!(text.contains("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"), "not an AP242 header");
        assert_eq!(file.solids.len(), 1, "expected one body");
        assert_eq!(file.declared_unit, Some(DeclaredUnit::Millimetre));
        let volume: f64 = file.solids.iter().map(|s| s.volume()).sum();
        assert!((volume - 137780.94).abs() < 0.01, "volume {volume:.4} mm3, expected 137780.94");

        let [min, max] = bounds(&file.solids);
        let size = max - min;
        assert!((size - DVec3::new(92.0, 24.0, 92.0)).abs().max_element() < 1e-3, "size {size:?}");

        let mesh = tessellate_display(&file.solids).expect("tessellate Z-Axis Motor Mount");
        assert!(!mesh.indices.is_empty(), "no triangles");
        assert_eq!(mesh.indices.len() % 3, 0, "index count is not a multiple of 3");
    }

    #[test]
    fn bundled_fixtures_declare_millimetres() {
        for path in [fixture_path(), ap214_fixture_path()] {
            let file = read_step_file(&path).expect("read fixture");
            assert_eq!(file.declared_unit, Some(DeclaredUnit::Millimetre), "{}", path.display());
        }
    }

    #[test]
    fn solidcraft_export_keeps_face_names_and_design_stamp() {
        let text = std::fs::read_to_string(fixture_path()).expect("read fixture text");
        assert!(text.contains("hole_wall"), "face name hole_wall not in export");
        assert!(text.contains("boss_wall"), "face name boss_wall not in export");
        assert!(text.contains("solidcraft:design-hash="), "design hash stamp missing");
    }
}

/// Pack a display mesh for binary IPC to the frontend. Little-endian layout:
///
/// | bytes | content |
/// |---|---|
/// | 0..4 | `u32` vertex count `V` |
/// | 4..8 | `u32` index count `I` |
/// | next 12·V | `f32` positions, x y z per vertex |
/// | next 12·V | `f32` normals, x y z per vertex |
/// | next 4·I | `u32` triangle indices |
/// | next 4·I/3 | `u32` face number of each triangle (see `faces::triangle_faces`) |
///
/// Values are narrowed to `f32` for the GPU. Geometry stays `f64` in Rust.
pub fn pack_mesh_for_ipc(mesh: &Mesh, face_of_triangle: &[u32]) -> Vec<u8> {
    let v = mesh.vertices.len();
    let i = mesh.indices.len();
    debug_assert_eq!(face_of_triangle.len(), i / 3, "one face number per triangle");
    let mut out = Vec::with_capacity(8 + 24 * v + 4 * i + 4 * (i / 3));
    out.extend_from_slice(&(v as u32).to_le_bytes());
    out.extend_from_slice(&(i as u32).to_le_bytes());
    for p in &mesh.vertices {
        for c in [p.x, p.y, p.z] {
            out.extend_from_slice(&(c as f32).to_le_bytes());
        }
    }
    for n in &mesh.normals {
        for c in [n.x, n.y, n.z] {
            out.extend_from_slice(&(c as f32).to_le_bytes());
        }
    }
    for &idx in &mesh.indices {
        out.extend_from_slice(&(idx as u32).to_le_bytes());
    }
    for &face in face_of_triangle {
        out.extend_from_slice(&face.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod ipc_tests {
    use super::*;

    #[test]
    fn packed_mesh_has_expected_length_and_counts() {
        let part = m0_test_part().expect("build test part");
        let mesh = tessellate_display(&part).expect("tessellate");
        let faces = crate::faces::model_faces(&part);
        let of_triangle = crate::faces::triangle_faces(&mesh, &faces);
        let bytes = pack_mesh_for_ipc(&mesh, &of_triangle);
        let v = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let i = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        assert_eq!(v, mesh.vertices.len());
        assert_eq!(i, mesh.indices.len());
        assert_eq!(bytes.len(), 8 + 24 * v + 4 * i + 4 * (i / 3));
    }

    #[test]
    fn every_triangle_belongs_to_a_known_face() {
        let part = m0_test_part().expect("build test part");
        let mesh = tessellate_display(&part).expect("tessellate");
        let faces = crate::faces::model_faces(&part);
        let of_triangle = crate::faces::triangle_faces(&mesh, &faces);
        assert_eq!(of_triangle.len(), mesh.indices.len() / 3);
        assert!(of_triangle.iter().all(|&f| (f as usize) < faces.len()), "a triangle has no face");
    }

    #[test]
    fn packed_positions_match_mesh_vertices() {
        let part = m0_test_part().expect("build test part");
        let mesh = tessellate_display(&part).expect("tessellate");
        let faces = crate::faces::model_faces(&part);
        let bytes = pack_mesh_for_ipc(&mesh, &crate::faces::triangle_faces(&mesh, &faces));
        let first = &mesh.vertices[0];
        let read = |off: usize| f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
        assert_eq!(read(8), first.x as f32);
        assert_eq!(read(12), first.y as f32);
        assert_eq!(read(16), first.z as f32);
    }
}
