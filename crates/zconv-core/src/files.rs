use std::{io, path::Path};

/// Transcodes using the output filename's extension and never overwrites files.
pub fn convert_file(input_path: impl AsRef<Path>, output_path: impl AsRef<Path>) -> io::Result<()> {
    crate::conversion::convert_to_path(input_path.as_ref(), output_path.as_ref())
}
