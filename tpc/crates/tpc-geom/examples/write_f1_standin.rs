//! Writes the F1 stand-in part (`f1_standin_part`, built from F1.md) to
//! `tpc/testdata/f1/f1-standin.step`. Run with `cargo run -p tpc-geom --example write_f1_standin`.
fn main() {
    let part = tpc_geom::f1_standin_part().expect("build F1 stand-in");
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1/f1-standin.step");
    tpc_geom::write_step_file(&part, &out).expect("write STEP");
    println!("wrote {}", out.display());
}
