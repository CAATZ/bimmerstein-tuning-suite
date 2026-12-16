//! User-owned MAF transfers. Keep the Python v1 file format in the pilot profile.
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io, path::PathBuf};
use tauri::State;

pub struct Catalog(pub PathBuf);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Transfer {
    id: String,
    display_name: String,
    default_tube_diameter_in: f64,
    flow_values_kg_per_hr: Vec<f64>,
}

#[derive(Serialize, Deserialize)]
struct File {
    catalog_version: String,
    records: Vec<Transfer>,
}

impl File {
    fn validate(&self) -> Result<(), String> {
        if self.catalog_version != "v1" {
            return Err("Expected a v1 MAF transfer catalog.".into());
        }
        let mut ids = HashSet::new();
        for entry in &self.records {
            if entry.id.is_empty() || !ids.insert(&entry.id) || entry.display_name.trim().is_empty()
            {
                return Err("Each transfer needs a name and a unique ID.".into());
            }
            if !entry.default_tube_diameter_in.is_finite()
                || entry.default_tube_diameter_in <= 0.
                || entry.flow_values_kg_per_hr.len() != 256
                || entry.flow_values_kg_per_hr.iter().any(|v| !v.is_finite())
            {
                return Err(format!(
                    "{} needs a positive inside diameter and 256 finite flow values.",
                    entry.display_name
                ));
            }
        }
        Ok(())
    }
}

impl Catalog {
    fn read(&self) -> Result<Option<Vec<Transfer>>, String> {
        let bytes = match fs::read(&self.0) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Could not read MAF transfers. {e}")),
        };
        let file: File = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        file.validate()?;
        Ok(Some(file.records))
    }

    fn save(&self, records: Vec<Transfer>) -> Result<(), String> {
        // Never replace an unreadable or newer profile with a fallback list.
        // A missing profile and a deliberately emptied catalog remain valid.
        self.read()
            .map_err(|e| format!("The existing MAF catalog could not be read. {e}"))?;
        self.write(records)
    }

    fn write(&self, records: Vec<Transfer>) -> Result<(), String> {
        let file = File {
            catalog_version: "v1".into(),
            records,
        };
        file.validate()?;
        let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        fs::create_dir_all(self.0.parent().unwrap())
            .and_then(|()| suite_engine::write_file(&self.0, &bytes))
            .map_err(|e| format!("Could not save MAF transfers. {e}"))
    }
}

#[tauri::command]
pub fn maf_transfers(catalog: State<Catalog>) -> Result<Option<Vec<Transfer>>, String> {
    catalog.read()
}

#[tauri::command]
pub fn save_maf_transfers(catalog: State<Catalog>, records: Vec<Transfer>) -> Result<(), String> {
    catalog.save(records)
}

#[tauri::command]
pub async fn export_transfers(records: Vec<Transfer>) -> Result<bool, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Export MAF transfer catalog")
        .add_filter("MAF transfer catalog", &["json"])
        .set_file_name("maf-transfers.json")
        .save_file()
        .await
    else {
        return Ok(false);
    };
    Catalog(file.path().to_path_buf()).write(records)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_profile_never_becomes_a_normal_empty_save() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = Catalog(dir.path().join("maf-transfer-functions.json"));
        for original in [r#"{"catalog_version":"v2","records":[]}"#, "malformed"] {
            fs::write(&catalog.0, original).unwrap();
            assert!(catalog.read().is_err());
            assert!(catalog.save(vec![]).is_err());
            assert_eq!(fs::read_to_string(&catalog.0).unwrap(), original);
        }
    }

    #[test]
    fn round_trip_and_delete_with_invalid_drafts_preserving_previous_data() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = Catalog(dir.path().join("pilot/maf-transfer-functions.json"));
        assert_eq!(catalog.read().unwrap(), None);
        let mut record = Transfer {
            id: "test".into(),
            display_name: "Example".into(),
            default_tube_diameter_in: 2.6,
            flow_values_kg_per_hr: (0..256).map(f64::from).collect(),
        };
        let original = vec![record.clone()];
        catalog.save(original.clone()).unwrap();
        assert_eq!(catalog.read().unwrap(), Some(original.clone()));
        assert!(catalog.save(vec![record.clone(), record.clone()]).is_err());
        record.flow_values_kg_per_hr.pop();
        assert!(catalog.save(vec![record]).is_err());
        assert_eq!(catalog.read().unwrap(), Some(original));
        catalog.save(vec![]).unwrap();
        assert_eq!(catalog.read().unwrap(), Some(vec![]));
    }
}
