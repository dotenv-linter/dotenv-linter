use std::{
    io::{self, Read},
    path::Path,
};

use crate::Result;

pub(crate) const STDIN_PATH: &str = "-";
pub(crate) const STDIN_DISPLAY_NAME: &str = "<stdin>";

pub(crate) fn is_stdin(path: &Path) -> bool {
    path == Path::new(STDIN_PATH)
}

pub(crate) fn read() -> Result<String> {
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes)?;

    String::from_utf8(bytes).map_err(|_| "standard input is not valid UTF-8".into())
}
