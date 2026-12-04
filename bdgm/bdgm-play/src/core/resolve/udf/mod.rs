use std::path::Path;

use crate::core::{StateHandler, error::Result, request::ExtractedSource};
use bdgm::game::Game;

pub mod hadris;
pub mod mkiso;

pub trait DiscReader {
    fn get_manifest(&self) -> Result<Option<Game>>;
    fn extract(&self, on_state: &mut dyn StateHandler) -> Result<ExtractedSource>;
}

/// Checks whether the host path parser yields exactly one normal component for the name.
fn is_safe_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }

    let mut components = Path::new(name).components();
    matches!(components.next(), Some(std::path::Component::Normal(_)))
        && components.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::is_safe_name;

    #[test]
    fn safe_names_only_allow_a_single_normal_component() {
        for name in ["file.txt", "dir-file", "a.b", "game"] {
            assert!(is_safe_name(name), "{name} should be safe");
        }

        for name in ["", ".", "..", "/absolute", "dir/file", "a/../b"] {
            assert!(!is_safe_name(name), "{name} should not be safe");
        }
    }
}
