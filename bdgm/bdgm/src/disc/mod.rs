pub mod mkiso;

use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use crate::{
    error::{BDGMError, EntryError},
    game::ValidatedGame,
};

/// A writer for BDGM UDF images
pub trait ImageWriter {
    /// Writes the specified root entry into a new image using this image writer.
    /// Returns a
    fn write(
        &self,
        root: &Entry,
        volume_name: VolumeName,
        filename: &Path,
        is_dvd: bool,
    ) -> anyhow::Result<()>;
}

/// A single filesystem file or directory entry.
#[derive(Debug, Clone)]
pub enum Entry {
    File {
        source: PathBuf,
        path: PathBuf,
    },
    Directory {
        path: PathBuf,
        source: PathBuf,
        children: Vec<Entry>,
    },
}

impl Entry {
    /// Scans a directory and returns an `Entry` of the root directory, including all descendants.
    pub fn scan_dir(root: impl AsRef<Path>) -> anyhow::Result<Entry> {
        let root = root.as_ref();
        let mut children: Vec<Entry> = Vec::new();

        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let path = entry.path();

            let relative_path = path.strip_prefix(root)?.to_path_buf();

            if path.is_dir() {
                children.push(Entry::scan_entry(&path, relative_path)?);
            } else {
                children.push(Entry::File {
                    source: path.canonicalize()?,
                    path: relative_path,
                });
            }
        }

        Ok(Entry::Directory {
            path: PathBuf::new(),
            source: root.canonicalize()?,
            children,
        })
    }

    /// Scans a single file or directory and creates an `Entry` containing all children
    fn scan_entry(source: &Path, path: PathBuf) -> io::Result<Entry> {
        if source.is_dir() {
            let mut children = Vec::new();

            for entry in fs::read_dir(source)? {
                let entry = entry?;
                let child_source = entry.path();

                let child_name = child_source.file_name().unwrap();

                children.push(Entry::scan_entry(&child_source, child_name.into())?);
            }

            Ok(Entry::Directory {
                path,
                source: source.canonicalize()?,
                children,
            })
        } else {
            Ok(Entry::File {
                source: source.canonicalize()?,
                path: path.file_name().unwrap().into(),
            })
        }
    }

    /// Writes a directory `Entry` including its children into a UDF image file.
    ///
    /// Validates `BDGM/DISC.BDGM` and requires an `APP` directory with a direct file
    /// entry matching the manifest's executable path. Creates or truncates `output`.
    ///
    /// Returns errors for a file entry, missing required entries, invalid manifest,
    /// source or output I/O failures, or UDF writing failures.
    pub fn write_udf(
        &self,
        writer: impl ImageWriter,
        output: PathBuf,
        is_dvd: bool,
    ) -> anyhow::Result<()> {
        match self {
            Entry::File { source: _, path: _ } => Err(EntryError::EntryIsFile.into()),
            Entry::Directory {
                path: _, children, ..
            } => {
                let mut bdgm_dir_children = Vec::new();
                children
                    .iter()
                    .find(|it| match it {
                        Entry::Directory { path, children, .. } if path == "BDGM" => {
                            bdgm_dir_children = children.to_vec();
                            true
                        }
                        _ => false,
                    })
                    .ok_or(BDGMError::BDGMDirectoryMissing)?;
                let mut manifest_path = PathBuf::new();
                bdgm_dir_children
                    .iter()
                    .find(|it| match it {
                        Entry::File { source, path } if path == "DISC.BDGM" => {
                            manifest_path = source.to_path_buf();
                            true
                        }
                        _ => false,
                    })
                    .ok_or(BDGMError::DiscFileMissing)?;
                let mut manifest = fs::File::open(manifest_path)?;
                let mut contents = String::new();
                manifest.read_to_string(&mut contents)?;

                let game = ValidatedGame::validate_manifest(&contents)?;
                let executable = game.executable();

                let mut app_dir_children = Vec::new();
                bdgm_dir_children
                    .iter()
                    .find(|it| match it {
                        Entry::Directory { path, children, .. } if path == "APP" => {
                            app_dir_children = children.to_vec();
                            true
                        }
                        _ => false,
                    })
                    .ok_or(BDGMError::AppDirectoryMissing)?;
                app_dir_children
                    .iter()
                    .find(|it| match it {
                        Entry::File { source: _, path } => *path == *executable,
                        _ => false,
                    })
                    .ok_or(BDGMError::ExecutableMissing(
                        executable.to_string_lossy().into_owned(),
                    ))?;

                writer.write(self, VolumeName::from(game.name()), &output, is_dvd)
            }
        }
    }
}

pub struct VolumeName {
    _name: String,
}
impl VolumeName {
    pub fn from(game_name: &str) -> Self {
        let mut result = String::new();
        let mut hexadectets = 0usize;
        let mut is_wide = false;
        for chr in game_name.chars() {
            if chr == '\0' {
                continue;
            }

            let new_hexadectets = hexadectets + chr.len_utf16();
            let new_wide = is_wide || chr as u32 > 0xFF;

            let new_len = 1 + new_hexadectets * if new_wide { 2 } else { 1 };
            if new_len > 31 {
                break;
            }

            result.push(chr);
            hexadectets = new_hexadectets;
            is_wide = new_wide
        }
        VolumeName {
            _name: if result.is_empty() {
                "BDGM".to_string()
            } else {
                result
            },
        }
    }

    pub fn name(&self) -> &str {
        &self._name
    }
}

#[cfg(test)]
mod test {
    use super::VolumeName;

    fn name(input: &str) -> String {
        VolumeName::from(input).name().to_string()
    }

    #[test]
    fn empty_name_falls_back_to_bdgm() {
        assert_eq!(name(""), "BDGM");
    }

    #[test]
    fn short_name_unchanged() {
        assert_eq!(name("Test Game"), "Test Game");
    }

    #[test]
    fn ascii_limit_is_thirty_units() {
        assert_eq!(name(&"a".repeat(30)), "a".repeat(30));
        assert_eq!(name(&"a".repeat(31)), "a".repeat(30));
    }

    #[test]
    fn latin1_limit_is_thirty_units() {
        assert_eq!(name(&"é".repeat(30)), "é".repeat(30));
        assert_eq!(name(&"é".repeat(31)), "é".repeat(30));
    }

    #[test]
    fn wide_limit_is_fifteen_units() {
        assert_eq!(name(&"日".repeat(15)), "日".repeat(15));
        assert_eq!(name(&"日".repeat(16)), "日".repeat(15));
    }

    #[test]
    fn encoding_boundary_is_ff() {
        assert_eq!(name(&"ÿ".repeat(30)), "ÿ".repeat(30));
        assert_eq!(name(&"Ā".repeat(15)), "Ā".repeat(15));
        assert_eq!(name(&"Ā".repeat(16)), "Ā".repeat(15));
    }

    #[test]
    fn wide_char_widens_preceding_chars() {
        let fourteen_ascii = "a".repeat(14);
        let fifteen_ascii = "a".repeat(15);

        assert_eq!(
            name(&format!("{fourteen_ascii}日")),
            format!("{fourteen_ascii}日")
        );
        assert_eq!(name(&format!("{fifteen_ascii}日")), fifteen_ascii);
    }

    #[test]
    fn wide_first_limits_following_ascii() {
        let fourteen_ascii = "a".repeat(14);
        let fifteen_ascii = "a".repeat(15);

        assert_eq!(
            name(&format!("日{fourteen_ascii}")),
            format!("日{fourteen_ascii}")
        );
        assert_eq!(
            name(&format!("日{fifteen_ascii}")),
            format!("日{fourteen_ascii}")
        );
    }

    #[test]
    fn truncation_stops_at_first_oversized_char() {
        let input = format!("{}日{}", "a".repeat(20), "b".repeat(20));

        assert_eq!(name(&input), "a".repeat(20));
    }

    #[test]
    fn surrogate_pairs_count_two_units() {
        assert_eq!(name(&"😀".repeat(7)), "😀".repeat(7));
        assert_eq!(name(&"😀".repeat(8)), "😀".repeat(7));
    }

    #[test]
    fn result_is_char_prefix_of_input() {
        for input in [
            "a".repeat(31),
            "é".repeat(31),
            "日".repeat(16),
            "😀".repeat(8),
            format!("{}日{}", "a".repeat(20), "b".repeat(20)),
            format!("日{}", "a".repeat(30)),
        ] {
            let result = name(&input);

            assert!(
                input.starts_with(&result),
                "{result:?} should be a prefix of {input:?}"
            );
        }
    }

    #[test]
    fn nul_character_skipped() {
        assert_eq!(name("a\0b"), "ab");
    }
}
