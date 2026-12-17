// centroid.rhai: Centroid CNC12 mill dialect (spec 7.3, S1).
//
// The Rust emitter decides what moves and which axes change. This script only
// formats the words. A unit value () means "do not write this axis or word".
//
// Checked against the local CNC12 mill manual (GandMcodes):
//   G54 to G59 select the work offset (GandMcodes: E1 to E6 are equivalent); the setup's
//     number is written after the header, before the first Z move.
//   T<n> M6 with the T word before M6; G43 H<n> after it.
//   G81 / G83 with R, Q, F; G98 for initial-point return; G80 cancels.
//   I/J are incremental from the start point. R-format arcs are not written.

fn words(x, y, z) {
    let s = "";
    if x != () { s += " X" + fmt3(x); }
    if y != () { s += " Y" + fmt3(y); }
    if z != () { s += " Z" + fmt3(z); }
    s
}

fn feed_word(f) {
    if f == () { "" } else { " F" + fmt_feed(f) }
}

fn program_start(clearance, n) {
    "G21 G90 G17 G94\n" + work_offset(n) + "\nG0 Z" + fmt3(clearance)
}

fn work_offset(n) {
    "G" + fmt_int(53 + n)
}

fn program_end() {
    "M30"
}

fn tool_change(n) {
    "T" + fmt_int(n) + " M6\nG43 H" + fmt_int(n)
}

fn spindle_on(rpm) {
    "S" + fmt_int(rpm) + " M3"
}

fn spindle_off() {
    "M5"
}

fn coolant_on() {
    "M8"
}

fn coolant_off() {
    "M9"
}

fn cycle_off() {
    "G80"
}

fn rapid(x, y, z) {
    "G0" + words(x, y, z)
}

fn linear(x, y, z, f) {
    "G1" + words(x, y, z) + feed_word(f)
}

fn arc(cw, x, y, z, i, j, f) {
    let g = if cw { "G2" } else { "G3" };
    g + words(x, y, z) + " I" + fmt3(i) + " J" + fmt3(j) + feed_word(f)
}

fn drill(kind, x, y, z, r, q, f) {
    let s = "G98 " + kind + words(x, y, z) + " R" + fmt3(r);
    if q != () { s += " Q" + fmt3(q); }
    s + feed_word(f)
}
