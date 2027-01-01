use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use unityfs::AssetManager;
use unityfs::export::{ExportOptions, export_bundle_file, unity_value_to_json, write_unique_file};
use unityfs::value::UnityValue;

use crate::{Filter, progress_bar, report_on};

const DUMPED: &[(i32, &str)] = &[(1, "gameobjects"), (4, "transforms"), (21, "materials"), (74, "animationclips"), (114, "monobehaviours"), (115, "monoscripts")];

fn each_file(message: &'static str, files: &[PathBuf], run: impl Fn(&Path) -> Result<usize, String> + Sync) -> usize {
    let bar = progress_bar(message);
    let report = report_on(&bar);
    let done = AtomicUsize::new(0);
    let written = files
        .par_iter()
        .map(|file| {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(file))).unwrap_or_else(|_| Err("unreadable".to_string()));
            report(done.fetch_add(1, Ordering::Relaxed) + 1, files.len());
            result.unwrap_or_else(|error| {
                bar.println(format!("{}: {}", file.display(), error));
                0
            })
        })
        .sum();
    bar.finish();
    written
}

fn name_of(value: &UnityValue) -> &str {
    value.get("m_Name").and_then(UnityValue::as_str).unwrap_or("")
}

fn wanted_objects(file: &Path, filter: &Filter) -> Result<Option<HashMap<String, HashSet<i64>>>, String> {
    if filter.name.is_none() && filter.kind.is_none() {
        return Ok(None);
    }
    let manager = AssetManager::open_path(file).map_err(|e| e.to_string())?;
    let mut wanted: HashMap<String, HashSet<i64>> = HashMap::new();
    for (asset, serialized) in &manager.files {
        for object in serialized.objects.iter().filter(|o| filter.has_class(o.type_name())) {
            if filter.name.is_none() || manager.read_object_value(asset, 0, object.path_id).is_ok_and(|v| filter.has_name(name_of(&v))) {
                wanted.entry(asset.clone()).or_default().insert(object.path_id);
            }
        }
    }
    Ok(Some(wanted))
}

pub fn extract_by_file(files: &[PathBuf], dest: &Path, hdr: bool, filter: &Filter) -> usize {
    each_file("Assets", files, |file| {
        let options = ExportOptions { by_file: true, hdr, objects: wanted_objects(file, filter)?, ..Default::default() };
        export_bundle_file(file, dest, &options)
    })
}

pub fn dump_metadata(files: &[PathBuf], dest: &Path, by_file: bool, filter: &Filter) -> usize {
    each_file("Metadata", files, |file| {
        let manager = AssetManager::open_path(file).map_err(|e| e.to_string())?;
        let mut written = 0;
        for (asset, serialized) in &manager.files {
            for object in &serialized.objects {
                let Some((_, folder)) = DUMPED.iter().find(|(id, _)| *id == object.class_id) else { continue };
                if !filter.has_class(object.type_name()) {
                    continue;
                }
                let Ok(value) = manager.read_object_value(asset, 0, object.path_id) else { continue };
                let name = name_of(&value);
                if !filter.has_name(name) {
                    continue;
                }
                let stem = unityfs::export::export_file_name(name, &object.type_name().to_lowercase());
                let dir = if by_file { dest.join(file.file_stem().unwrap_or_default()) } else { dest.to_path_buf() }.join(folder);
                let json = serde_json::to_vec_pretty(&unity_value_to_json(&value)).map_err(|e| e.to_string())?;
                write_unique_file(&dir, &format!("{}_{}.json", stem, object.path_id), &json).map_err(|e| e.to_string())?;
                written += 1;
            }
        }
        Ok(written)
    })
}
