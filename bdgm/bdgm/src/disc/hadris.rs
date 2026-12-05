use std::{
    fs,
    path::{Path, PathBuf},
};

use hadris_udf::{
    UdfRevision,
    write::{SimpleDir, SimpleFile, UdfWriteOptions, UdfWriter},
};

use crate::{
    disc::{Entry, ImageWriter, VolumeName},
    error::EntryError,
};

pub struct HadrisImageWriter {}

impl HadrisImageWriter {
    pub fn new() -> Self {
        HadrisImageWriter {}
    }
}
impl Default for HadrisImageWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageWriter for HadrisImageWriter {
    fn write(
        &self,
        root: &Entry,
        volume_name: VolumeName,
        filename: &Path,
        is_dvd: bool,
    ) -> anyhow::Result<()> {
        let simple_dir = entry_to_simple_dir(root)?;
        write_simple_dir(
            &simple_dir,
            volume_name._name,
            filename.into(),
            if is_dvd {
                UdfRevision::V2_01
            } else {
                UdfRevision::V2_50
            },
        )
    }
}

/// Writes a `hadris_udf::sync::SimpleDir` into a UDF image file.
fn write_simple_dir(
    root: &SimpleDir,
    name: String,
    output: PathBuf,
    revision: UdfRevision,
) -> anyhow::Result<()> {
    let options = UdfWriteOptions {
        volume_id: name,
        revision,
        ..UdfWriteOptions::default()
    };

    let output_file = fs::File::create(output)?;
    let output = UdfWriter::create(output_file, root, options)?;
    println!(
        "Wrote {} 2048-byte sectors, total size: {} B",
        output.sectors_written,
        output.sectors_written as u64 * 2048
    );

    Ok(())
}

/// Creates a `hadris_udf::sync::SimpleDir` from a directory `Entry`.
fn entry_to_simple_dir(entry: &Entry) -> anyhow::Result<SimpleDir> {
    match entry {
        Entry::File { source: _, path: _ } => Result::Err(EntryError::EntryIsFile.into()),
        Entry::Directory { path, children, .. } => {
            let mut root = SimpleDir::new(path.to_string_lossy());
            for entry in children {
                match entry {
                    Entry::File { source, path } => {
                        let data = fs::read(source)?;
                        root.add_file(SimpleFile::new(path.to_string_lossy(), data));
                    }
                    Entry::Directory { path, .. } => {
                        let mut child = entry_to_simple_dir(entry)?;
                        child.name = path.to_string_lossy().into_owned();
                        root.add_dir(child);
                    }
                }
            }
            Ok(root)
        }
    }
}

#[cfg(test)]
mod test {
    use std::{fs, path::PathBuf};

    use hadris_udf::UdfVolume;
    use tempfile::tempdir;

    use crate::disc::{Entry, hadris::HadrisImageWriter};

    #[test]
    fn sample_dir_written_with_hadris() {
        let disc = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../disc");
        let temp = tempdir().expect("create temporary directory");
        let output = temp.path().join("result.udf");

        let entry = Entry::scan_dir(&disc).expect("scan sample disc");
        entry
            .write_udf(HadrisImageWriter::new(), output.clone(), false)
            .expect("write sample disc");

        assert!(
            fs::metadata(&output).expect("read output metadata").len() > 0,
            "the written image should not be empty"
        );

        let file = fs::File::open(&output).expect("open written image");
        let volume = UdfVolume::open(file).expect("open written UDF image");
        let root = volume.root_dir().expect("read UDF root");
        assert!(
            root.find("BDGM").is_some(),
            "the written image should contain the BDGM directory"
        );
    }
}
