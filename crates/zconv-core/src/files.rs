use std::{io, path::Path};

/// Transcodes using the output filename's extension and never overwrites files.
pub fn convert_file(input_path: impl AsRef<Path>, output_path: impl AsRef<Path>) -> io::Result<()> {
    convert_file_with_progress(input_path, output_path, |_| {})
}

/// Transcodes to an exact path and reports encoded media seconds.
pub fn convert_file_with_progress(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    progress: impl FnMut(f64),
) -> io::Result<()> {
    crate::conversion::convert_to_path(input_path.as_ref(), output_path.as_ref(), progress)
}
