use std::fs;
use suite_engine::write_file;
use tempfile::tempdir;

#[test]
fn save_as_then_replace_beyond_the_windows_legacy_path_length() {
    let root = tempdir().unwrap();
    let folder = root
        .path()
        .join("long directory ".repeat(9).trim())
        .join("with spaces ".repeat(12).trim());
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("calibration.bin");
    write_file(&path, b"one").unwrap();
    write_file(&path, b"two").unwrap();
    assert_eq!(fs::read(path).unwrap(), b"two");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
}

#[test]
fn interrupted_export_preserves_previous_file_and_allows_retry() {
    use std::io::{self, Read};
    struct Interrupted;
    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("source unavailable"))
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("output.csv");
    std::fs::write(&path, b"original").unwrap();
    let source = b"partial".as_slice().chain(Interrupted);
    assert!(suite_engine::write_stream(&path, source).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    suite_engine::write_stream(&path, io::repeat(42).take(100_000)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), vec![42; 100_000]);
}

#[test]
fn replace_only_the_chosen_directory_entry() {
    let d = tempdir().unwrap();
    let a = d.path().join("a.bin");
    let b = d.path().join("b.bin");
    write_file(&a, b"original").unwrap();
    write_file(&d.path().join("./a.bin"), b"replaced").unwrap();
    assert_eq!(fs::read(&a).unwrap(), b"replaced");
    // Some restricted Windows accounts cannot create hard links.
    let count = match fs::hard_link(&a, &b) {
        Ok(()) => {
            write_file(&b, b"new").unwrap();
            assert_eq!(fs::read(b).unwrap(), b"new");
            2
        }
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::Unsupported
            ) =>
        {
            1
        }
        Err(e) => panic!("{e}"),
    };
    assert_eq!(fs::read(a).unwrap(), b"replaced");
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), count);
}
