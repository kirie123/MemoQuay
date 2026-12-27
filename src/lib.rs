mod catalog;
mod compact;
mod document;
mod files;
mod history;
mod library;
mod media;
mod ocr;
mod protocol;
mod search;

pub use catalog::*;
pub use document::*;
pub use files::{Change, Store};
pub use history::*;
pub use library::*;
pub use media::*;
pub use protocol::*;
pub use search::*;

pub type Result<T> = std::result::Result<T, String>;

pub(crate) fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
