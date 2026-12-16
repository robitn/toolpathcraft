//! The `.tpc` project container (spec 4.5, D-25): a zip archive holding `project.json` and
//! `model/part.step`. Saves are atomic: the archive is written beside the target and renamed
//! over it. Entries this build does not write are kept on save.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The project file inside the container.
pub const PROJECT_ENTRY: &str = "project.json";
/// The embedded STEP copy, the geometry source of truth (spec 4.5).
pub const STEP_ENTRY: &str = "model/part.step";

/// SHA-256 of `bytes` as lower-case hex (spec 4.5, `source.sha256`).
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The entries of a container, as bytes. `other` holds entries this build does not write, and
/// they are kept on save.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Archive {
    pub project_json: Vec<u8>,
    pub step: Vec<u8>,
    pub other: BTreeMap<String, Vec<u8>>,
}

/// The temporary file a save writes before it renames the archive over the target.
pub fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or(OsStr::new("")).to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

/// Read a container. Both `project.json` and `model/part.step` must be present.
pub fn read_archive(path: &Path) -> Result<Archive, String> {
    let shown = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("{shown}: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("{shown}: not a .tpc container: {e}"))?;
    let mut project_json = None;
    let mut step = None;
    let mut other = BTreeMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("{shown}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| format!("{shown}: {e}"))?.into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| format!("{shown}: {name}: {e}"))?;
        match name.as_str() {
            PROJECT_ENTRY => project_json = Some(bytes),
            STEP_ENTRY => step = Some(bytes),
            _ => {
                other.insert(name, bytes);
            }
        }
    }
    Ok(Archive {
        project_json: project_json.ok_or_else(|| format!("{shown}: no {PROJECT_ENTRY} entry"))?,
        step: step.ok_or_else(|| format!("{shown}: no {STEP_ENTRY} entry"))?,
        other,
    })
}

/// Write a container atomically. The archive is written to a temporary file beside `path` and
/// then renamed over it. A failed write leaves the previous file as it was.
pub fn write_archive(path: &Path, archive: &Archive) -> Result<(), String> {
    if archive.other.contains_key(PROJECT_ENTRY) || archive.other.contains_key(STEP_ENTRY) {
        return Err(format!("{}: an extra entry uses a reserved name", path.display()));
    }
    let tmp = temp_path(path);
    let result = write_to(&tmp, archive)
        .and_then(|()| std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display())));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn write_to(tmp: &Path, archive: &Archive) -> Result<(), String> {
    let shown = tmp.display();
    let file = std::fs::File::create(tmp).map_err(|e| format!("{shown}: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    // Entries carry the save time. The zip default is 1980-01-01 when the `time` feature is off.
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default_for_write());
    let mut entries: Vec<(&str, &[u8])> = vec![(PROJECT_ENTRY, &archive.project_json), (STEP_ENTRY, &archive.step)];
    entries.extend(archive.other.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())));
    for (name, bytes) in entries {
        zip.start_file(name, options).map_err(|e| format!("{shown}: {e}"))?;
        zip.write_all(bytes).map_err(|e| format!("{shown}: {e}"))?;
    }
    let file = zip.finish().map_err(|e| format!("{shown}: {e}"))?;
    file.sync_all().map_err(|e| format!("{shown}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tpc-container-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Write a zip with exactly these entries, bypassing `write_archive`, so a test can make a
    /// container the app would not write.
    fn raw_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn archive() -> Archive {
        Archive { project_json: b"{\"schemaVersion\":1}".to_vec(), step: b"STEP".to_vec(), other: BTreeMap::new() }
    }

    #[test]
    fn a_written_archive_reads_back_with_the_same_entries() {
        let path = dir("roundtrip").join("a.tpc");
        let mut a = archive();
        a.other.insert("notes/readme.txt".into(), b"kept".to_vec());
        write_archive(&path, &a).unwrap();
        assert_eq!(read_archive(&path).unwrap(), a);
    }

    #[test]
    fn a_container_without_project_json_is_rejected() {
        let path = dir("no-project").join("a.tpc");
        raw_zip(&path, &[(STEP_ENTRY, b"STEP")]);
        assert!(read_archive(&path).unwrap_err().contains(PROJECT_ENTRY));
    }

    #[test]
    fn a_container_without_the_step_entry_is_rejected() {
        let path = dir("no-step").join("a.tpc");
        raw_zip(&path, &[(PROJECT_ENTRY, b"{}")]);
        assert!(read_archive(&path).unwrap_err().contains(STEP_ENTRY));
    }

    #[test]
    fn a_file_that_is_not_a_zip_is_rejected() {
        let path = dir("not-zip").join("a.tpc");
        std::fs::write(&path, b"not a zip archive").unwrap();
        assert!(read_archive(&path).is_err());
    }

    #[test]
    fn a_failed_write_leaves_the_previous_file_intact() {
        let path = dir("atomic").join("a.tpc");
        let mut old = archive();
        old.step = b"OLD".to_vec();
        write_archive(&path, &old).unwrap();
        let before = std::fs::read(&path).unwrap();
        // The temporary file cannot be created because a directory is in its way.
        std::fs::create_dir(temp_path(&path)).unwrap();
        assert!(write_archive(&path, &archive()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn entries_are_dated_when_saved_not_1980() {
        let path = dir("dated").join("a.tpc");
        write_archive(&path, &archive()).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let stamp = zip.by_index(0).unwrap().last_modified().expect("entry has a timestamp");
        assert!(stamp.year() >= 2025, "entry dated {}", stamp.year());
    }

    #[test]
    fn a_successful_write_leaves_no_temporary_file() {
        let path = dir("no-temp").join("a.tpc");
        write_archive(&path, &archive()).unwrap();
        assert!(!temp_path(&path).exists());
    }
}

#[cfg(test)]
mod hash_tests {
    use super::sha256_hex;

    #[test]
    fn sha256_hex_matches_the_known_digest_of_abc() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
