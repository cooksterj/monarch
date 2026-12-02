//! Colour and layout helpers for the CLI's own reports (`monarch setup`,
//! `monarch doctor`): theme colours as ANSI escapes, only where the output
//! is a terminal that wants them.

mod colour_depth;
mod home_path;
mod painter;
mod terminal_traits;

pub(crate) use colour_depth::ColourDepth;
pub(crate) use home_path::HomePath;
pub(crate) use painter::Painter;
pub(crate) use terminal_traits::TerminalTraits;
