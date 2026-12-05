use std::fs;

use libmkiso::{AllocationMode, UdfImage, UdfOptions, UdfPartition, UdfRevision};

use crate::{
    disc::{Entry, ImageWriter, VolumeName},
    error::EntryError,
};

pub struct MkisoImageWriter {}

impl MkisoImageWriter {
    pub fn new() -> Self {
        Self {}
    }
}

impl Default for MkisoImageWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageWriter for MkisoImageWriter {
    fn write(
        &self,
        root: &super::Entry,
        volume_name: VolumeName,
        filename: &std::path::Path,
        is_dvd: bool,
    ) -> anyhow::Result<()> {
        let entry = match root {
            Entry::File { .. } => return Result::Err(EntryError::EntryIsFile.into()),
            Entry::Directory { .. } => root,
        };

        let options = get_udf_options(is_dvd, volume_name._name);

        let mut image = UdfImage::new();
        add_entry(&mut image, entry, "")?;
        image.write(&filename.with_extension("part"), &options)?;
        fs::rename(filename.with_extension("part"), filename)?;

        Ok(())
    }
}

fn add_entry(image: &mut UdfImage, entry: &Entry, prefix: &str) -> anyhow::Result<()> {
    match entry {
        Entry::File { source, path } => {
            let path = path
                .to_str()
                .ok_or_else(|| {
                    anyhow::anyhow!("non-UTF-8 path: {} at {}", path.display(), source.display())
                })?
                .to_string();
            let path = if prefix.is_empty() {
                path
            } else {
                format!("{prefix}/{path}")
            };

            image.add_file(path, source)?;
        }
        Entry::Directory {
            path,
            children,
            source,
        } => {
            let path = path
                .to_str()
                .ok_or_else(|| {
                    anyhow::anyhow!("non-UTF-8 path: {} at {}", path.display(), source.display())
                })?
                .to_string();
            let path = if prefix.is_empty() {
                path
            } else {
                if path.is_empty() {
                    prefix.to_string()
                } else {
                    format!("{prefix}/{path}")
                }
            };
            if !path.is_empty() {
                image.add_directory(&path)?;
            }
            for entry in children {
                add_entry(image, entry, &path)?;
            }
        }
    }
    Ok(())
}

fn get_udf_options(is_dvd: bool, volume_name: String) -> UdfOptions {
    if is_dvd {
        UdfOptions {
            revision: UdfRevision::V201,
            partition: UdfPartition::Physical,
            allocation: AllocationMode::Long,
            label: volume_name,
            max_entries: 1_000_000,
            max_metadata_bytes: 256 << 20,
            ..UdfOptions::default()
        }
    } else {
        UdfOptions {
            revision: UdfRevision::V250,
            partition: UdfPartition::Metadata { mirror: true },
            allocation: AllocationMode::Long,
            label: volume_name,
            max_entries: 1_000_000,
            max_metadata_bytes: 256 << 20,
            ..UdfOptions::default()
        }
    }
}

#[cfg(test)]
mod test {
    use std::{fs, path::PathBuf};

    use libmkiso::{UdfEntryKind, UdfLimits, UdfReader};
    use tempfile::tempdir;

    use crate::disc::{Entry, mkiso::MkisoImageWriter};

    #[test]
    fn sample_dir_written_with_mkiso() {
        let disc = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../disc");
        let temp = tempdir().expect("create temporary directory");
        let output = temp.path().join("result.udf");

        println!("{}", disc.canonicalize().unwrap().display());

        let entry = Entry::scan_dir(&disc).expect("scan sample disc");
        entry
            .write_udf(MkisoImageWriter::new(), output.clone(), false)
            .expect("write sample disc");

        assert!(
            fs::metadata(&output).expect("read output metadata").len() > 0,
            "the written image should not be empty"
        );

        let image = fs::read(&output).expect("read written UDF image");

        let reader = UdfReader::open(
            &image,
            UdfLimits {
                max_entries: 1_000_000,
                max_metadata_bytes: 256 << 20,
                max_entry_bytes: 256 << 30,
                max_total_bytes: 256 << 30,
                max_input_bytes: 256 << 30,
                max_nesting_depth: 64,
            },
        )
        .expect("open written UDF image");

        assert!(
            reader.entries().iter().any(|entry| {
                entry.kind == UdfEntryKind::Directory
                    && entry.name.rsplit('/').next() == Some("BDGM")
            }),
            "the written image should contain the BDGM directory"
        );
    }
}
