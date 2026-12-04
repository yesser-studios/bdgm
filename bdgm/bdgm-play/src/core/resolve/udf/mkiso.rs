use std::{
    fs::{self, File},
    io::{self, Read, Seek},
    path::PathBuf,
    str::FromStr,
};

use bdgm::game::Game;
use libmkiso::{ReadAt, UdfReader, udf};
use tempfile::tempdir;

use crate::core::{
    AppError, ExtractError, Result, State,
    request::ExtractedSource,
    resolve::udf::{DiscReader, is_safe_name},
};

pub struct ReadAtWrapper {
    file: File,
    len: u64,
}
impl ReadAtWrapper {
    pub(crate) fn new(file: File) -> io::Result<Self> {
        Ok(Self {
            len: file.metadata()?.len(),
            file,
        })
    }
}
impl ReadAt for ReadAtWrapper {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let mut file = &self.file;
        file.seek(io::SeekFrom::Start(offset))?;
        file.read(buf)
    }
}

pub struct MkisoDiscReader<'a> {
    reader: UdfReader<'a>,
}

impl<'a> MkisoDiscReader<'a> {
    pub(crate) fn new(source: impl ReadAt + 'a) -> Result<Self> {
        let reader = UdfReader::open_source(source, limits()).map_err(udf_error)?;

        Ok(Self { reader })
    }

    pub(crate) fn from_file(file: File) -> Result<Self> {
        Self::new(ReadAtWrapper::new(file)?)
    }
}

impl<'a> DiscReader for MkisoDiscReader<'a> {
    fn get_manifest(&self) -> crate::core::Result<Option<bdgm::game::Game>> {
        if let Some((i, _)) = self
            .reader
            .entries()
            .iter()
            .enumerate()
            .find(|(_, e)| e.kind == udf::EntryKind::File && e.name == "BDGM/DISC.BDGM")
            && let Ok(bytes) = self.reader.read_entry(i, 256 << 30)
            && let Ok(content) = String::from_utf8(bytes)
        {
            Ok(Game::from_str(&content).ok())
        } else {
            Ok(None)
        }
    }

    fn extract(
        &self,
        on_state: &mut dyn crate::core::StateHandler,
    ) -> crate::core::Result<crate::core::request::ExtractedSource> {
        let temp = tempdir().map_err(ExtractError::IoError)?;

        for (i, entry) in self.reader.entries().iter().enumerate() {
            let Some(path) = to_safe_path(&entry.name) else {
                continue;
            };
            let target = temp.path().join(&path);
            let total_size: u64 = self
                .reader
                .entries()
                .iter()
                .filter(|entry| entry.kind == udf::EntryKind::File)
                .map(|entry| entry.size)
                .sum();
            let mut current_size: u64 = 0;

            on_state.change_state(State::Extracting(Some((current_size, total_size))));

            match entry.kind {
                udf::EntryKind::File
                    if entry.stream.is_none()
                        && let Some(parent) = target.parent() =>
                {
                    fs::create_dir_all(parent).map_err(ExtractError::IoError)?;
                    let mut file = File::options()
                        .create(true)
                        .truncate(true)
                        .write(true)
                        .open(target)
                        .map_err(ExtractError::IoError)?;
                    self.reader.extract(i, &mut file).map_err(udf_error)?;
                    current_size += entry.size;
                    on_state.change_state(State::Extracting(Some((current_size, total_size))));
                }
                udf::EntryKind::Directory => {
                    fs::create_dir_all(&target).map_err(ExtractError::IoError)?
                }
                _ => continue,
            }
        }

        Ok(ExtractedSource {
            path: temp.path().to_path_buf(),
            _tempdir: Some(temp),
        })
    }
}

fn limits() -> libmkiso::udf::Limits {
    libmkiso::udf::Limits {
        max_entries: 1_000_000,
        max_metadata_bytes: 256 << 20,
        max_entry_bytes: 256 << 30,
        max_total_bytes: 256 << 30,
        max_input_bytes: 256 << 30,
        max_nesting_depth: 64,
    }
}

fn udf_error(error: udf::Error) -> AppError {
    ExtractError::IoError(io::Error::new(
        io::ErrorKind::InvalidData,
        error.to_string(),
    ))
    .into()
}

fn to_safe_path(file_name: &str) -> Option<PathBuf> {
    let mut output = PathBuf::new();
    for part in file_name.split('/') {
        if !is_safe_name(part) {
            return None;
        }
        output.push(part);
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn open_mkiso_reader_rejects_non_udf_data() {
        let temp = tempdir().expect("create temporary directory");
        let path = temp.path().join("not-udf");
        fs::write(&path, b"not a udf volume").expect("write invalid UDF data");
        let file = File::open(path).expect("open invalid UDF data");

        let result = MkisoDiscReader::from_file(file);

        assert!(matches!(result, Err(AppError::ExtractError(_))));
    }
}
