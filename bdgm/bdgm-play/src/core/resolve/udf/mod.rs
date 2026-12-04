use crate::core::{StateHandler, error::Result, request::ExtractedSource};
use bdgm::game::Game;

pub mod hadris;

pub trait DiscReader {
    fn get_manifest(&self) -> Result<Option<Game>>;
    fn extract(&self, on_state: &mut dyn StateHandler) -> Result<ExtractedSource>;
}
