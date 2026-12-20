//! Temporary, read-only snapshots, separate from the editable ROMs and definition library.
use super::{ByteComparison, ByteDiff, Session, files};
use rfd::AsyncFileDialog;
use serde::Serialize;
use std::{path::PathBuf, sync::Mutex};
use tauri::State;

#[derive(Default)]
pub struct Files {
    token: u64,
    images: Option<[Vec<u8>; 2]>,
}

#[derive(Serialize)]
pub struct Report {
    token: u64,
    paths: [PathBuf; 2],
    same: bool,
    #[serde(flatten)]
    summary: ByteComparison,
    rows: Vec<ByteDiff>,
}

pub(super) fn page(a: &[u8], b: &[u8], start: usize) -> Vec<ByteDiff> {
    (start..a.len().max(b.len()))
        .filter(|&i| a.get(i) != b.get(i))
        .take(128)
        .map(|i| (i, a.get(i).copied(), b.get(i).copied()))
        .collect()
}

impl Files {
    fn load(&mut self, paths: [PathBuf; 2]) -> Result<Report, String> {
        let left = files::read(&paths[0])?;
        let right = files::read(&paths[1])?;
        let summary = Session::compare_bytes(&left, &right);
        let rows = page(&left, &right, 0);
        self.token += 1;
        self.images = Some([left, right]);
        Ok(Report {
            token: self.token,
            same: suite_engine::same_path(&paths[0], &paths[1]),
            paths,
            summary,
            rows,
        })
    }

    fn rows(&self, token: u64, start: usize) -> Result<Vec<ByteDiff>, String> {
        let [left, right] = self
            .images
            .as_ref()
            .filter(|_| self.token == token)
            .ok_or("The disk comparison changed. Choose both files again.")?;
        Ok(page(left, right, start))
    }

    fn close(&mut self, token: u64) {
        if token == self.token {
            self.images = None;
        }
    }
}

#[tauri::command]
pub async fn open_raw_compare(state: State<'_, Mutex<Files>>) -> Result<Option<Report>, String> {
    let mut paths = [PathBuf::new(), PathBuf::new()];
    for (path, side) in paths.iter_mut().zip(["left", "right"]) {
        let Some(file) = AsyncFileDialog::new()
            .set_title(format!("Compare BINs · Choose {side} file"))
            .add_filter("Calibration image", &["bin", "hex", "rom"])
            .add_filter("All files", &["*"])
            .pick_file()
            .await
        else {
            return Ok(None);
        };
        *path = file.path().to_owned();
    }
    state
        .lock()
        .map_err(|_| "Disk comparison unavailable.")?
        .load(paths)
        .map(Some)
}

#[tauri::command(async)]
pub fn diff_raw_bytes(
    state: State<Mutex<Files>>,
    token: u64,
    start: usize,
) -> Result<Vec<ByteDiff>, String> {
    state
        .lock()
        .map_err(|_| "Disk comparison unavailable.")?
        .rows(token, start)
}

#[tauri::command]
pub fn close_raw_compare(state: State<Mutex<Files>>, token: u64) -> Result<(), String> {
    state
        .lock()
        .map_err(|_| "Disk comparison unavailable.")?
        .close(token);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_compare_reads_only_disk_bytes_and_pages_the_same_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let paths = ["left.bin", "right.bin"].map(|name| dir.path().join(name));
        std::fs::write(&paths[0], [0; 130]).unwrap();
        let mut right = vec![1; 131];
        right[2] = 0;
        std::fs::write(&paths[1], right).unwrap();
        let mut files = Files::default();
        let report = files.load(paths.clone()).unwrap();
        assert_eq!(report.summary.sizes, [130, 131]);
        assert_eq!(report.summary.different, 130);
        assert_eq!(report.summary.blocks, 2);
        assert_eq!(report.summary.first, Some(0));
        assert_eq!(report.summary.last, Some(130));
        assert!(!report.same);
        assert_eq!(report.rows.len(), 128);
        assert_eq!(report.rows[127], (128, Some(0), Some(1)));
        std::fs::write(&paths[1], [0; 130]).unwrap();
        assert_eq!(
            files.rows(report.token, 129).unwrap(),
            [(129, Some(0), Some(1)), (130, None, Some(1))]
        );
        let missing = dir.path().join("missing.bin");
        assert!(files.load([paths[0].clone(), missing]).is_err());
        assert_eq!(files.rows(report.token, 0).unwrap(), report.rows);
        let next = files.load([paths[0].clone(), paths[0].clone()]).unwrap();
        assert!(next.same && next.rows.is_empty());
        assert_eq!(next.summary.different, 0);
        assert!(files.rows(report.token, 0).is_err());
        files.close(report.token);
        assert!(files.rows(next.token, 0).is_ok());
        files.close(next.token);
        assert!(files.rows(next.token, 0).is_err());
        assert_eq!(std::fs::read(&paths[0]).unwrap(), [0; 130]);
        assert_eq!(std::fs::read(&paths[1]).unwrap(), [0; 130]);
    }
}
