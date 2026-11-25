use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::Manager;

fn canonical(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|e| format!("无法解析路径 {}: {e}", path.display()))
}

/// Windows `canonicalize` returns extended-length paths (`\\?\C:\...`).
/// Strip that prefix for user-facing messages; keep it for file operations.
fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.into_owned()
    }
}

fn require_dir(path: &Path) -> Result<PathBuf, String> {
    let p = canonical(path)?;
    if !p.is_dir() {
        return Err(format!("不是文件夹: {}", display_path(&p)));
    }
    Ok(p)
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        ".jpg", ".jpeg", ".png", ".webp", ".gif", ".bmp", ".tif", ".tiff", ".avif",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

fn safe_file_name(name: &str) -> Result<&str, String> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains(':')
    {
        return Err(format!("非法文件名: {name}"));
    }
    Ok(name)
}

fn rejected_dir(base: &Path) -> PathBuf {
    base.join("_rejected")
}

fn selection_path(base: &Path) -> PathBuf {
    base.join("selection.json")
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImageEntry {
    pub name: String,
    pub path: String,
    pub size: u64,
    /// True when the file lives in `_rejected`.
    pub rejected: bool,
}

/// Result of a move/restore attempt. `outcome` is one of
/// `moved` | `already` | `missing` | `conflict`; `path` is the file's
/// current location (empty when `missing`).
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileOpResult {
    pub outcome: String,
    pub path: String,
}

/// Where a photo file currently lives. `side` is one of
/// `root` | `rejected` | `missing`; `path` is None when missing.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileLoc {
    pub side: String,
    pub path: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SelectionState {
    /// filename -> { status, stars }
    #[serde(default)]
    pub files: std::collections::HashMap<String, FileState>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileState {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub stars: u8,
}

/// List images in the user-selected folder (any path they chose).
/// Scans the root and `_rejected` so rejected photos survive a reload.
#[tauri::command]
pub fn list_images(dir: String) -> Result<Vec<ImageEntry>, String> {
    let base = require_dir(Path::new(&dir))?;

    let mut entries = vec![];
    scan_images(&base, false, &mut entries)?;
    scan_images(&rejected_dir(&base), true, &mut entries)?;
    // Root entries first so same-name pairs keep a stable order.
    entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.rejected.cmp(&b.rejected)));
    Ok(entries)
}

fn scan_images(dir: &Path, rejected: bool, entries: &mut Vec<ImageEntry>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_image_name(&name) {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        entries.push(ImageEntry {
            name,
            path: path.to_string_lossy().to_string(),
            size,
            rejected,
        });
    }
    Ok(())
}

/// Load sidecar selection.json from the photo folder.
#[tauri::command]
pub fn load_selection(dir: String) -> Result<SelectionState, String> {
    let base = require_dir(Path::new(&dir))?;
    let path = selection_path(&base);
    if !path.is_file() {
        return Ok(SelectionState::default());
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| format!("selection.json 解析失败: {e}"))
}

/// Save sidecar selection.json (status + stars only; never touch image EXIF).
#[tauri::command]
pub fn save_selection(dir: String, state: SelectionState) -> Result<String, String> {
    let base = require_dir(Path::new(&dir))?;
    let path = selection_path(&base);
    let json = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

/// Move a photo into `<folder>/_rejected` (soft delete).
/// outcome: `moved` (renamed into `_rejected`; dest gets a timestamp suffix
/// on name collision), `already` (already there), `missing` (nowhere found).
#[tauri::command]
pub fn reject_file(dir: String, file_name: String) -> Result<FileOpResult, String> {
    let base = require_dir(Path::new(&dir))?;
    let name = safe_file_name(&file_name)?;
    let src = base.join(name);
    let dest_dir = rejected_dir(&base);
    let in_rejected = dest_dir.join(name).is_file();

    if !src.is_file() {
        return Ok(FileOpResult {
            outcome: if in_rejected {
                "already".into()
            } else {
                "missing".into()
            },
            path: if in_rejected {
                dest_dir.join(name).to_string_lossy().to_string()
            } else {
                String::new()
            },
        });
    }

    if !dest_dir.exists() {
        fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    }
    let mut dest = dest_dir.join(name);
    if dest.exists() {
        let stem = Path::new(name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "img".into());
        let ext = Path::new(name)
            .extension()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        dest = if ext.is_empty() {
            dest_dir.join(format!("{stem}_{ts}"))
        } else {
            dest_dir.join(format!("{stem}_{ts}.{ext}"))
        };
    }
    fs::rename(&src, &dest).map_err(|e| format!("移动失败 {name}: {e}"))?;
    Ok(FileOpResult {
        outcome: "moved".into(),
        path: dest.to_string_lossy().to_string(),
    })
}

/// Move a photo back from `<folder>/_rejected` (undo reject).
/// outcome: `moved`, `already` (already in root), `missing`, `conflict`.
#[tauri::command]
pub fn restore_file(dir: String, file_name: String) -> Result<FileOpResult, String> {
    let base = require_dir(Path::new(&dir))?;
    let name = safe_file_name(&file_name)?;
    let src = rejected_dir(&base).join(name);
    let dest = base.join(name);
    let in_root = dest.is_file();

    if !src.is_file() {
        return Ok(FileOpResult {
            outcome: if in_root {
                "already".into()
            } else {
                "missing".into()
            },
            path: if in_root {
                dest.to_string_lossy().to_string()
            } else {
                String::new()
            },
        });
    }
    if in_root {
        return Ok(FileOpResult {
            outcome: "conflict".into(),
            path: dest.to_string_lossy().to_string(),
        });
    }

    fs::rename(&src, &dest).map_err(|e| format!("恢复失败 {name}: {e}"))?;
    Ok(FileOpResult {
        outcome: "moved".into(),
        path: dest.to_string_lossy().to_string(),
    })
}

/// Report where a photo file currently lives: `root` | `rejected` | `missing`.
#[tauri::command]
pub fn check_file(dir: String, file_name: String) -> Result<FileLoc, String> {
    let base = require_dir(Path::new(&dir))?;
    let name = safe_file_name(&file_name)?;
    let root = base.join(name);
    if root.is_file() {
        return Ok(FileLoc {
            side: "root".into(),
            path: Some(root.to_string_lossy().to_string()),
        });
    }
    let rej = rejected_dir(&base).join(name);
    if rej.is_file() {
        return Ok(FileLoc {
            side: "rejected".into(),
            path: Some(rej.to_string_lossy().to_string()),
        });
    }
    Ok(FileLoc {
        side: "missing".into(),
        path: None,
    })
}

/// Move `from` → `to`. `fs::rename` cannot cross drives on Windows,
/// so fall back to copy + delete for cross-volume moves.
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(from, to).map_err(|e| format!("复制失败: {e}"))?;
            fs::remove_file(from).map_err(|e| format!("已复制但无法删除源文件: {e}"))?;
            Ok(())
        }
    }
}

/// Export keepers: copy or move into dest (default `<src>/selected`).
/// `overwrite` (default false): what to do when dest already has the same
/// file name — false skips the file, true replaces it.
#[tauri::command]
pub fn export_keepers(
    src_dir: String,
    dest_dir: Option<String>,
    file_names: Vec<String>,
    mode: Option<String>,
    overwrite: Option<bool>,
) -> Result<String, String> {
    if file_names.is_empty() {
        return Err("没有要导出的文件".into());
    }
    let src = require_dir(Path::new(&src_dir))?;
    let dest = match dest_dir {
        Some(d) if !d.trim().is_empty() => {
            let d = PathBuf::from(d.trim());
            if !d.exists() {
                fs::create_dir_all(&d).map_err(|e| format!("无法创建导出目录: {e}"))?;
            }
            require_dir(&d)?
        }
        _ => {
            let d = src.join("selected");
            if !d.exists() {
                fs::create_dir_all(&d).map_err(|e| format!("无法创建导出目录: {e}"))?;
            }
            require_dir(&d)?
        }
    };

    let do_move = matches!(mode.as_deref(), Some("move"));
    let overwrite = overwrite.unwrap_or(false);
    let mut n = 0u32;
    let mut skipped = 0u32;
    for name in file_names {
        let name = safe_file_name(&name)?;
        let from = src.join(name);
        if !from.is_file() {
            return Err(format!("文件不存在: {name}"));
        }
        let to = dest.join(name);
        if !overwrite && to.exists() {
            skipped += 1;
            continue;
        }
        if do_move {
            move_file(&from, &to).map_err(|e| format!("移动失败 {name}: {e}"))?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("复制失败 {name}: {e}"))?;
        }
        n += 1;
    }
    let verb = if do_move { "移动" } else { "复制" };
    let mut msg = format!("{verb} {n} 张到 {}", display_path(&dest));
    if skipped > 0 {
        msg.push_str(&format!("（跳过 {skipped} 张同名）"));
    }
    Ok(msg)
}

/// Allow WebView to read images from this folder (asset protocol scope).
#[tauri::command]
pub fn allow_read_dir(app: tauri::AppHandle, dir: String) -> Result<String, String> {
    let path = require_dir(Path::new(&dir))?;
    app.asset_protocol_scope()
        .allow_directory(&path, true)
        .map_err(|e| format!("无法允许读取目录: {e}"))?;
    // also allow _rejected thumbs if needed later
    let rej = rejected_dir(&path);
    if rej.is_dir() {
        let _ = app.asset_protocol_scope().allow_directory(&rej, true);
    }
    Ok(path.to_string_lossy().to_string())
}

/// Repo demo folder (optional starting point).
#[tauri::command]
pub fn demo_dir() -> Result<String, String> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("photos");
    Ok(p.to_string_lossy().to_string())
}

#[derive(Serialize, Clone, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PhotoMeta {
    pub iso: String,
    pub shutter: String,
    pub aperture: String,
    pub exposure: String,
    pub focal: String,
    pub lens: String,
    pub size: String,
}

fn ratio_to_string(v: &exif::Rational) -> String {
    if v.denom == 0 {
        return "—".into();
    }
    let n = v.num as f64;
    let d = v.denom as f64;
    let val = n / d;
    if val == 0.0 {
        return "—".into();
    }
    if (val - val.round()).abs() < 1e-9 {
        format!("{}", val.round() as i64)
    } else if val >= 1.0 {
        format!("{val:.1}")
    } else {
        format!("{val:.3}")
    }
}

fn exposure_time_to_string(v: &exif::Rational) -> String {
    if v.num == 0 || v.denom == 0 {
        return "—".into();
    }
    let val = v.num as f64 / v.denom as f64;
    if val >= 1.0 {
        format!("{val:.0}s")
    } else if val > 0.0 {
        format!("1/{:.0}s", (1.0 / val).round())
    } else {
        "—".into()
    }
}

fn fnumber_to_string(v: &exif::Rational) -> String {
    if v.denom == 0 {
        return "—".into();
    }
    let val = v.num as f64 / v.denom as f64;
    if val <= 0.0 {
        return "—".into();
    }
    format!("f/{:.1}", val)
}

fn bias_to_string(v: &exif::Rational) -> String {
    if v.denom == 0 {
        return "—".into();
    }
    let val = v.num as f64 / v.denom as f64;
    if val == 0.0 {
        "0 EV".into()
    } else {
        format!("{val:+.1} EV")
    }
}

fn sratio_to_string(v: &exif::SRational) -> String {
    if v.denom == 0 {
        return "—".into();
    }
    let val = v.num as f64 / v.denom as f64;
    if val == 0.0 {
        "0".into()
    } else if (val - val.round()).abs() < 1e-9 {
        format!("{}", val.round() as i64)
    } else {
        format!("{val:.1}")
    }
}

fn sbias_to_string(v: &exif::SRational) -> String {
    if v.denom == 0 {
        return "—".into();
    }
    let val = v.num as f64 / v.denom as f64;
    if val == 0.0 {
        "0 EV".into()
    } else {
        format!("{val:+.1} EV")
    }
}

fn ascii_first(v: &[Vec<u8>]) -> String {
    for part in v {
        let s: String = part
            .iter()
            .copied()
            .map(|b| b as char)
            .collect::<String>()
            .trim_end_matches('\0')
            .trim()
            .to_string();
        if !s.is_empty() {
            return s;
        }
    }
    String::new()
}

fn field_display(fields: &exif::Exif, tag: exif::Tag) -> String {
    match fields.get_field(tag, exif::In::PRIMARY) {
        Some(f) => match &f.value {
            exif::Value::Rational(v) if !v.is_empty() => {
                if tag == exif::Tag::ExposureTime {
                    exposure_time_to_string(&v[0])
                } else if tag == exif::Tag::FNumber {
                    fnumber_to_string(&v[0])
                } else if tag == exif::Tag::ExposureBiasValue {
                    bias_to_string(&v[0])
                } else if tag == exif::Tag::FocalLength {
                    format!("{} mm", ratio_to_string(&v[0]))
                } else {
                    ratio_to_string(&v[0])
                }
            }
            exif::Value::SRational(v) if !v.is_empty() => {
                if tag == exif::Tag::ExposureBiasValue {
                    sbias_to_string(&v[0])
                } else {
                    format!("{}", sratio_to_string(&v[0]))
                }
            }
            exif::Value::Short(v) if !v.is_empty() => format!("{}", v[0]),
            exif::Value::Long(v) if !v.is_empty() => format!("{}", v[0]),
            exif::Value::Ascii(v) if !v.is_empty() => ascii_first(v),
            other => format!("{other:?}"),
        },
        None => "—".into(),
    }
}

fn pick_lens(fields: &exif::Exif) -> String {
    for tag in [exif::Tag::LensModel, exif::Tag::LensMake] {
        if let Some(f) = fields.get_field(tag, exif::In::PRIMARY) {
            match &f.value {
                exif::Value::Ascii(v) if !v.is_empty() => {
                    let s = ascii_first(v);
                    if !s.is_empty() && s != "—" {
                        return s;
                    }
                }
                exif::Value::Rational(v) if v.len() >= 2 => {
                    let lo = ratio_to_string(&v[0]);
                    let hi = ratio_to_string(&v[1]);
                    return format!("{lo}–{hi} mm");
                }
                _ => {}
            }
        }
    }
    "—".into()
}

/// Read basic EXIF + pixel size for one photo. Missing fields become "—".
#[tauri::command]
pub fn read_photo_meta(dir: String, file_name: String) -> Result<PhotoMeta, String> {
    let base = require_dir(Path::new(&dir))?;
    let name = safe_file_name(&file_name)?;
    let mut path = base.join(name);
    if !path.is_file() {
        path = rejected_dir(&base).join(name);
    }
    if !path.is_file() {
        return Err(format!("文件不存在: {name}"));
    }

    let mut meta = PhotoMeta {
        iso: "—".into(),
        shutter: "—".into(),
        aperture: "—".into(),
        exposure: "—".into(),
        focal: "—".into(),
        lens: "—".into(),
        size: "—".into(),
    };

    let file = fs::File::open(&path).map_err(|e| e.to_string())?;
    let mut bufreader = std::io::BufReader::new(&file);
    let exif = exif::Reader::new().read_from_container(&mut bufreader).ok();

    if let Some(fields) = exif {
        let iso_field = fields
            .get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY)
            .or_else(|| fields.get_field(exif::Tag::ExposureIndex, exif::In::PRIMARY));
        if let Some(f) = iso_field {
            match &f.value {
                exif::Value::Short(v) if !v.is_empty() => meta.iso = format!("ISO {}", v[0]),
                exif::Value::Long(v) if !v.is_empty() => meta.iso = format!("ISO {}", v[0]),
                exif::Value::Rational(v) if !v.is_empty() => {
                    meta.iso = format!("ISO {}", ratio_to_string(&v[0]))
                }
                _ => {}
            }
        }

        meta.shutter = field_display(&fields, exif::Tag::ExposureTime);
        meta.aperture = field_display(&fields, exif::Tag::FNumber);
        meta.exposure = field_display(&fields, exif::Tag::ExposureBiasValue);
        meta.focal = field_display(&fields, exif::Tag::FocalLength);
        meta.lens = pick_lens(&fields);

        let w = field_display(&fields, exif::Tag::PixelXDimension);
        let h = field_display(&fields, exif::Tag::PixelYDimension);
        let w2 = field_display(&fields, exif::Tag::ImageWidth);
        let h2 = field_display(&fields, exif::Tag::ImageLength);
        let (ww, hh) = if w != "—" && h != "—" {
            (w, h)
        } else {
            (w2, h2)
        };
        if ww != "—" && hh != "—" {
            meta.size = format!("{ww} × {hh}");
        }
    }

    Ok(meta)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{
        check_file, display_path, export_keepers, list_images, load_selection, read_photo_meta,
        reject_file, restore_file, save_selection, selection_path, FileState, SelectionState,
    };

    fn tmp_photos() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "selector_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.jpg"), b"fake").unwrap();
        fs::write(dir.join("b.jpg"), b"fake").unwrap();
        dir.canonicalize().unwrap()
    }

    #[test]
    fn reject_moves_to_folder_and_restore_returns() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        let out = reject_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "moved");
        assert!(out.path.contains("_rejected"));
        assert!(!dir.join("a.jpg").exists());
        assert!(dir.join("_rejected").join("a.jpg").is_file());
        let back = restore_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(back.outcome, "moved");
        assert!(dir.join("a.jpg").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_and_restore_already_and_missing() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        // missing: never existed anywhere
        let out = reject_file(d.clone(), "zz.jpg".into()).unwrap();
        assert_eq!(out.outcome, "missing");
        assert!(out.path.is_empty());
        let out = restore_file(d.clone(), "zz.jpg".into()).unwrap();
        assert_eq!(out.outcome, "missing");
        // already: file is on the target side
        let out = reject_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "moved");
        let out = reject_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "already");
        let out = restore_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "moved");
        let out = restore_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "already");
        assert!(dir.join("a.jpg").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_conflict_when_same_name_on_both_sides() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        // Put a same-named copy into _rejected manually.
        let rej = dir.join("_rejected");
        fs::create_dir_all(&rej).unwrap();
        fs::write(rej.join("a.jpg"), b"copy").unwrap();
        let out = restore_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "conflict");
        // Both files untouched.
        assert!(dir.join("a.jpg").is_file());
        assert!(rej.join("a.jpg").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_moves_with_rename_on_collision() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        let rej = dir.join("_rejected");
        fs::create_dir_all(&rej).unwrap();
        fs::write(rej.join("a.jpg"), b"old").unwrap();
        let out = reject_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "moved");
        // Dest got a timestamp suffix; reported path must reflect the real name.
        let new_name = std::path::Path::new(&out.path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert_ne!(new_name, "a.jpg");
        assert!(rej.join(&new_name).is_file());
        assert!(rej.join("a.jpg").is_file());
        // Restoring under the new name works.
        let back = restore_file(d.clone(), new_name.clone()).unwrap();
        assert_eq!(back.outcome, "moved");
        assert!(dir.join(&new_name).is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_file_reports_side() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        let loc = check_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(loc.side, "root");
        assert!(loc.path.unwrap().contains("a.jpg"));
        reject_file(d.clone(), "a.jpg".into()).unwrap();
        let loc = check_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(loc.side, "rejected");
        assert!(loc.path.unwrap().contains("_rejected"));
        let loc = check_file(d.clone(), "zz.jpg".into()).unwrap();
        assert_eq!(loc.side, "missing");
        assert!(loc.path.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn selection_roundtrip() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        let mut files = HashMap::new();
        files.insert(
            "a.jpg".into(),
            FileState {
                status: "keep".into(),
                stars: 4,
            },
        );
        save_selection(
            d.clone(),
            SelectionState {
                files: files.clone(),
            },
        )
        .unwrap();
        let loaded = load_selection(d.clone()).unwrap();
        assert_eq!(loaded.files.get("a.jpg").unwrap().stars, 4);
        assert!(selection_path(&dir).is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_move_removes_from_source() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        let dest = dir.join("selected");
        let msg = export_keepers(
            d.clone(),
            Some(dest.to_string_lossy().to_string()),
            vec!["a.jpg".into()],
            Some("move".into()),
            Some(true),
        )
        .unwrap();
        assert!(msg.contains("移动"));
        // message must show a plain path, not the `\\?\` verbatim form
        assert!(!msg.contains(r"\\?\"));
        assert!(!dir.join("a.jpg").exists());
        assert!(dest.join("a.jpg").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_path_strips_verbatim_prefix() {
        let dir = tmp_photos();
        let shown = display_path(&dir);
        assert!(!shown.starts_with(r"\\?\"));
        // the stripped path must still point at the same folder
        assert!(Path::new(&shown).is_dir());
        assert_eq!(display_path(Path::new(r"C:\plain\path")), r"C:\plain\path");
        assert_eq!(display_path(Path::new(r"\\?\C:\x")), r"C:\x");
        assert_eq!(display_path(Path::new(r"\\?\UNC\srv\share")), r"\\srv\share");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_skips_existing_when_not_overwriting() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        let dest = dir.join("selected");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("a.jpg"), b"old").unwrap();
        let msg = export_keepers(
            d.clone(),
            Some(dest.to_string_lossy().to_string()),
            vec!["a.jpg".into(), "b.jpg".into()],
            Some("move".into()),
            Some(false),
        )
        .unwrap();
        // a.jpg skipped (kept in source, dest untouched), b.jpg moved
        assert!(msg.contains("跳过 1"));
        assert!(msg.contains("移动 1"));
        assert_eq!(fs::read(dest.join("a.jpg")).unwrap(), b"old");
        assert!(dir.join("a.jpg").is_file());
        assert!(!dir.join("b.jpg").exists());
        assert!(dest.join("b.jpg").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_overwrites_existing_when_requested() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        let dest = dir.join("selected");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("a.jpg"), b"old").unwrap();
        let msg = export_keepers(
            d.clone(),
            Some(dest.to_string_lossy().to_string()),
            vec!["a.jpg".into()],
            Some("copy".into()),
            Some(true),
        )
        .unwrap();
        assert!(msg.contains("复制 1"));
        assert!(!msg.contains("跳过"));
        assert_eq!(fs::read(dest.join("a.jpg")).unwrap(), b"fake");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_images_in_chosen_dir() {
        let dir = tmp_photos();
        let entries = list_images(dir.to_string_lossy().to_string()).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| !e.rejected));
        // Rejected photos stay listed (from `_rejected`) after a reload.
        reject_file(dir.to_string_lossy().to_string(), "a.jpg".into()).unwrap();
        let entries = list_images(dir.to_string_lossy().to_string()).unwrap();
        assert_eq!(entries.len(), 2);
        let a = entries.iter().find(|e| e.name == "a.jpg").unwrap();
        assert!(a.rejected);
        assert!(a.path.contains("_rejected"));
        assert_eq!(entries.iter().find(|e| e.name == "b.jpg").unwrap().rejected, false);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_meta_returns_struct() {
        let dir = tmp_photos();
        let meta = read_photo_meta(dir.to_string_lossy().to_string(), "a.jpg".into()).unwrap();
        // fake jpeg has no EXIF — fields stay "—"
        assert_eq!(meta.iso, "—");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_meta_falls_back_to_rejected() {
        let dir = tmp_photos();
        let d = dir.to_string_lossy().to_string();
        reject_file(d.clone(), "a.jpg".into()).unwrap();
        let meta = read_photo_meta(d, "a.jpg".into()).unwrap();
        assert_eq!(meta.iso, "—");
        let _ = fs::remove_dir_all(&dir);
    }
}
