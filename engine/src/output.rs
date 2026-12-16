use std::{
    io::{self, Read},
    path::Path,
};

/// Compare resolved paths like the editor's open-file and checksum-reference lookups.
pub fn same_path(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Replace the selected path only once the complete file has been flushed.
pub fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_stream(path, bytes)
}

/// In-place Save only. Confirm the contents after staging and flushing the new file.
pub fn write_file_if_unchanged(path: &Path, bytes: &[u8], baseline: &[u8]) -> io::Result<()> {
    replace(path, bytes, Some(baseline))
}

/// Export recordings without buffering the entire session in memory.
pub fn write_stream(path: &Path, input: impl Read) -> io::Result<()> {
    replace(path, input, None)
}

fn replace(path: &Path, mut input: impl Read, baseline: Option<&[u8]>) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // tempfile calls the Windows rename API directly. Give both paths the
    // extended prefix, resolving only the parent so Save As can create a file.
    #[cfg(windows)]
    let resolved = dir.canonicalize().ok();
    #[cfg(windows)]
    let dir = resolved.as_deref().unwrap_or(dir);
    #[cfg(windows)]
    let path = path
        .file_name()
        .map_or_else(|| path.to_owned(), |name| dir.join(name));
    let mut output = tempfile::NamedTempFile::new_in(dir)?;
    io::copy(&mut input, output.as_file_mut())?;
    drop(input);
    output.as_file().sync_all()?;
    if let Some(expected) = baseline {
        let unchanged = match std::fs::File::open(&path) {
            Ok(file) => {
                let mut actual = Vec::with_capacity(expected.len() + 1);
                file.take(expected.len() as u64 + 1)
                    .read_to_end(&mut actual)?;
                actual == expected
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e),
        };
        if !unchanged {
            return Err(io::Error::other(
                "File changed on disk. Reload, save a copy, or use Save As to confirm replacement.",
            ));
        }
    }
    output.persist(path)?;
    Ok(())
}
