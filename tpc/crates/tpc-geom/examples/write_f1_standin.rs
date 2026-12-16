//! Writes the F1 stand-in part and the changed F4 fixtures (`f1_fixture_part`, built from F1.md)
//! under `tpc/testdata/f1/`. F4 case (a) is the F1 model itself (`f1-fusion.step`), not written here.
//! Run with `cargo run -p tpc-geom --example write_f1_standin`.
use tpc_geom::F1Fixture;

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/f1");
    std::fs::create_dir_all(dir.join("f4")).expect("create f4 folder");
    let files = [
        (F1Fixture::Base, "f1-standin.step"),
        (F1Fixture::PocketWallMoved, "f4/f4-b-pocket-wall-moved.step"),
        (F1Fixture::Shifted, "f4/f4-c-shifted.step"),
        (F1Fixture::ShallowBottom, "f4/f4-d-shallow-bottom.step"),
    ];
    for (fixture, name) in files {
        let part = tpc_geom::f1_fixture_part(fixture).expect("build fixture");
        let out = dir.join(name);
        tpc_geom::write_step_file(&part, &out).expect("write STEP");
        println!("wrote {}", out.display());
    }
}
