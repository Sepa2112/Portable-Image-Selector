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

/// Camera RAW formats and metadata sidecars that belong to a photo:
/// whenever the photo (a previewable image) moves, these follow so a
/// RAW+JPG pair is never split across folders.
const COMPANION_EXTS: &[&str] = &[
    ".nef", ".nrw", // Nikon
    ".cr2", ".cr3", ".crw", // Canon
    ".arw", ".srf", ".sr2", // Sony
    ".orf", ".rw2", ".raf", // OM / Panasonic / Fujifilm
    ".pef", ".dng", ".srw", ".mrw", ".raw", ".rwl", ".3fr", ".erf", ".kdc", ".mdc", ".mef",
    ".mos", ".iiq", // other RAW
    ".xmp", ".aae", // metadata sidecars
];

fn is_companion_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    COMPANION_EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// ASCII-lowercased file stem, so `A.JPG` and `a.NEF` group together.
fn stem_lower(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Companion files of `primary_name` in `dir`: same stem, companion
/// extension. Excludes the primary itself (case-insensitive, Windows).
fn find_companions(dir: &Path, primary_name: &str) -> Vec<String> {
    let want = stem_lower(primary_name);
    if want.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    let Ok(read) = fs::read_dir(dir) else {
        return out;
    };
    for entry in read.flatten() {
        if !entry.path().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case(primary_name) {
            continue;
        }
        if is_companion_name(&name) && stem_lower(&name) == want {
            out.push(name);
        }
    }
    out.sort();
    out
}

/// Destination names for a primary + its companions moving into `dest_dir`.
/// Returns (src_name, dest_name) for every member. If any destination is
/// taken, the whole group shares a fresh stem (`{stem}_{unix_secs}`, bumped
/// until free) so renamed pairs stay matched; each member keeps its own
/// extension. The primary must be members[0].
fn plan_group_dests(
    dest_dir: &Path,
    members: &[String],
    primary_name: &str,
) -> Result<Vec<(String, String)>, String> {
    let any_collision = members
        .iter()
        .any(|m| dest_dir.join(m).exists());
    if !any_collision {
        return Ok(members.iter().map(|m| (m.clone(), m.clone())).collect());
    }
    let stem = Path::new(primary_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "img".into());
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for n in 0..100u32 {
        let new_stem = if n == 0 {
            format!("{stem}_{ts}")
        } else {
            format!("{stem}_{ts}_{n}")
        };
        let taken = members.iter().any(|m| {
            dest_dir
                .join(dest_name_for(m, &new_stem))
                .exists()
        });
        if !taken {
            return Ok(members
                .iter()
                .map(|m| (m.clone(), dest_name_for(m, &new_stem)))
                .collect());
        }
    }
    Err(format!("无法为 {primary_name} 找到可用的目标名"))
}

/// Same extension as `name`, but under `new_stem` (no extension → bare stem).
fn dest_name_for(name: &str, new_stem: &str) -> String {
    match Path::new(name).extension() {
        Some(ext) => format!("{new_stem}.{}", ext.to_string_lossy()),
        None => new_stem.to_string(),
    }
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

/// Move every (src, dest) pair in order; on the first failure, roll back
/// the ones already moved so a reject/restore never splits a RAW+JPG group.
fn move_group(pairs: &[(PathBuf, PathBuf)], verb: &str) -> Result<(), String> {
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (src, dest) in pairs {
        if let Err(e) = fs::rename(src, dest) {
            for (s, d) in done.iter().rev() {
                let _ = fs::rename(d, s);
            }
            let n = src
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            return Err(format!("{verb}失败 {n}: {e}"));
        }
        done.push((src.clone(), dest.clone()));
    }
    Ok(())
}

/// Move a photo (with its RAW/sidecar companions) into `<folder>/_rejected`.
/// outcome: `moved` (renamed into `_rejected`; the whole group gets a
/// timestamp-suffixed stem on name collision), `already` (already there),
/// `missing` (nowhere found). `already`/`missing` leave companions untouched.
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
    let mut members = vec![name.to_string()];
    members.extend(find_companions(&base, name));
    let planned = plan_group_dests(&dest_dir, &members, name)?;
    let pairs: Vec<(PathBuf, PathBuf)> = planned
        .iter()
        .map(|(s, d)| (base.join(s), dest_dir.join(d)))
        .collect();
    move_group(&pairs, "移动")?;
    Ok(FileOpResult {
        outcome: "moved".into(),
        path: pairs[0].1.to_string_lossy().to_string(),
    })
}

/// Move a photo (with its companions) back from `<folder>/_rejected`.
/// outcome: `moved`, `already` (already in root), `missing`, `conflict`.
/// Conflicts when any group member's name is already taken in root, so a
/// group is restored whole or not at all.
#[tauri::command]
pub fn restore_file(dir: String, file_name: String) -> Result<FileOpResult, String> {
    let base = require_dir(Path::new(&dir))?;
    let name = safe_file_name(&file_name)?;
    let rej = rejected_dir(&base);
    let src = rej.join(name);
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

    let mut members = vec![name.to_string()];
    members.extend(find_companions(&rej, name));
    if members.iter().any(|m| base.join(m).is_file()) {
        return Ok(FileOpResult {
            outcome: "conflict".into(),
            path: dest.to_string_lossy().to_string(),
        });
    }

    let pairs: Vec<(PathBuf, PathBuf)> = members
        .iter()
        .map(|m| (rej.join(m), base.join(m)))
        .collect();
    move_group(&pairs, "恢复")?;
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

/// Export keepers: copy or move into dest (default `<src>/selected`),
/// carrying each photo's RAW/sidecar companions so pairs stay together.
/// `overwrite` (default false): what to do when dest already has any of
/// the group's names — false skips the whole group, true replaces them.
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
    let mut companions = 0u32;
    for name in file_names {
        let name = safe_file_name(&name)?;
        let from = src.join(name);
        if !from.is_file() {
            return Err(format!("文件不存在: {name}"));
        }
        let mut members = vec![name.to_string()];
        members.extend(find_companions(&src, name));
        if !overwrite && members.iter().any(|m| dest.join(m).exists()) {
            skipped += 1;
            continue;
        }
        for (i, m) in members.iter().enumerate() {
            let f = src.join(m);
            if !f.is_file() {
                continue;
            }
            let t = dest.join(m);
            if do_move {
                move_file(&f, &t).map_err(|e| format!("移动失败 {m}: {e}"))?;
            } else {
                fs::copy(&f, &t).map_err(|e| format!("复制失败 {m}: {e}"))?;
            }
            if i > 0 {
                companions += 1;
            }
        }
        n += 1;
    }
    let verb = if do_move { "移动" } else { "复制" };
    let mut msg = format!("{verb} {n} 张到 {}", display_path(&dest));
    if skipped > 0 {
        msg.push_str(&format!("（跳过 {skipped} 张同名）"));
    }
    if companions > 0 {
        msg.push_str(&format!("（含 {companions} 个附属文件）"));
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
        check_file, display_path, export_keepers, find_companions, list_images, load_selection,
        plan_group_dests, read_photo_meta, reject_file, restore_file, save_selection,
        selection_path, FileState, SelectionState,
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

    #[test]
    fn find_companions_matches_raw_sidecars_case_insensitive() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        fs::write(dir.join("A.XMP"), b"side").unwrap();
        fs::write(dir.join("a.png"), b"other-image").unwrap();
        let mut got = find_companions(&dir, "A.JPG");
        got.sort();
        assert_eq!(got, vec!["A.XMP".to_string(), "a.NEF".to_string()]);
        // No companions for b.jpg.
        assert!(find_companions(&dir, "b.jpg").is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_moves_companions_with_primary() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        fs::write(dir.join("a.xmp"), b"side").unwrap();
        let d = dir.to_string_lossy().to_string();
        let out = reject_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "moved");
        let rej = dir.join("_rejected");
        assert!(rej.join("a.jpg").is_file());
        assert!(rej.join("a.NEF").is_file());
        assert!(rej.join("a.xmp").is_file());
        assert!(!dir.join("a.NEF").exists());
        // Untouched photo with no companions.
        assert!(dir.join("b.jpg").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_renames_whole_group_on_collision() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        fs::write(dir.join("a.xmp"), b"side").unwrap();
        // Only the companion collides in `_rejected` — the whole group renames.
        let rej = dir.join("_rejected");
        fs::create_dir_all(&rej).unwrap();
        fs::write(rej.join("a.NEF"), b"old").unwrap();
        let d = dir.to_string_lossy().to_string();
        let out = reject_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "moved");
        let new_name = out.path.rsplit(['\\', '/']).next().unwrap().to_string();
        assert_ne!(new_name, "a.jpg");
        let stem = new_name.trim_end_matches(".jpg").to_string();
        assert!(rej.join(&new_name).is_file());
        assert!(rej.join(format!("{stem}.NEF")).is_file());
        assert!(rej.join(format!("{stem}.xmp")).is_file());
        // Old colliding file untouched.
        assert_eq!(fs::read(rej.join("a.NEF")).unwrap(), b"old");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reject_already_or_missing_leaves_companions() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        let d = dir.to_string_lossy().to_string();
        // missing: no zz.jpg anywhere — companions untouched.
        let out = reject_file(d.clone(), "zz.jpg".into()).unwrap();
        assert_eq!(out.outcome, "missing");
        assert!(dir.join("a.NEF").is_file());
        // already: a.jpg sits in `_rejected` and root's copy is gone —
        // the orphan a.NEF stays in root.
        fs::remove_file(dir.join("a.jpg")).unwrap();
        let rej = dir.join("_rejected");
        fs::create_dir_all(&rej).unwrap();
        fs::write(rej.join("a.jpg"), b"copy").unwrap();
        let out = reject_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "already");
        assert!(dir.join("a.NEF").is_file());
        assert!(!rej.join("a.NEF").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_moves_companions_back() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        fs::write(dir.join("a.xmp"), b"side").unwrap();
        let d = dir.to_string_lossy().to_string();
        reject_file(d.clone(), "a.jpg".into()).unwrap();
        let back = restore_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(back.outcome, "moved");
        assert!(dir.join("a.jpg").is_file());
        assert!(dir.join("a.NEF").is_file());
        assert!(dir.join("a.xmp").is_file());
        assert!(!dir.join("_rejected").join("a.NEF").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_conflicts_if_any_member_exists_in_root() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        let rej = dir.join("_rejected");
        fs::create_dir_all(&rej).unwrap();
        // The group sits in `_rejected`...
        fs::rename(dir.join("a.jpg"), rej.join("a.jpg")).unwrap();
        fs::write(rej.join("a.NEF"), b"copy").unwrap();
        // ...but root already holds a stray a.NEF — companion name taken.
        let d = dir.to_string_lossy().to_string();
        let out = restore_file(d.clone(), "a.jpg".into()).unwrap();
        assert_eq!(out.outcome, "conflict");
        assert!(rej.join("a.jpg").is_file());
        assert!(rej.join("a.NEF").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_carries_companions_and_reports_count() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        fs::write(dir.join("a.xmp"), b"side").unwrap();
        let dest = dir.join("out");
        fs::create_dir_all(&dest).unwrap();
        let msg = export_keepers(
            dir.to_string_lossy().to_string(),
            Some(dest.to_string_lossy().to_string()),
            vec!["a.jpg".into(), "b.jpg".into()],
            Some("copy".into()),
            Some(false),
        )
        .unwrap();
        assert!(msg.contains("2 张"));
        assert!(msg.contains("含 2 个附属文件"));
        assert!(dest.join("a.jpg").is_file());
        assert!(dest.join("a.NEF").is_file());
        assert!(dest.join("a.xmp").is_file());
        assert!(dest.join("b.jpg").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_skips_whole_group_on_any_dest_collision() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        fs::write(dir.join("a.xmp"), b"side").unwrap();
        let dest = dir.join("out");
        fs::create_dir_all(&dest).unwrap();
        // Only a companion name collides — the whole a-group is skipped.
        fs::write(dest.join("a.NEF"), b"old").unwrap();
        export_keepers(
            dir.to_string_lossy().to_string(),
            Some(dest.to_string_lossy().to_string()),
            vec!["a.jpg".into(), "b.jpg".into()],
            Some("copy".into()),
            Some(false),
        )
        .unwrap();
        assert!(!dest.join("a.jpg").exists());
        assert!(!dest.join("a.xmp").exists());
        assert_eq!(fs::read(dest.join("a.NEF")).unwrap(), b"old");
        assert!(dest.join("b.jpg").is_file());
        // Sources untouched (copy mode).
        assert!(dir.join("a.jpg").is_file());
        assert!(dir.join("a.NEF").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_missing_primary_errors_with_companions_present() {
        let dir = tmp_photos();
        fs::write(dir.join("a.NEF"), b"raw").unwrap();
        let dest = dir.join("out");
        fs::create_dir_all(&dest).unwrap();
        let err = export_keepers(
            dir.to_string_lossy().to_string(),
            Some(dest.to_string_lossy().to_string()),
            vec!["zz.jpg".into()],
            Some("copy".into()),
            Some(false),
        )
        .unwrap_err();
        assert!(err.contains("zz.jpg"));
        assert!(!dest.join("zz.jpg").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn group_dest_stem_bumps_until_free() {
        let dir = tmp_photos();
        let dest = dir.join("_rejected");
        fs::create_dir_all(&dest).unwrap();
        // Whole group would collide (a.jpg taken) and every timestamp
        // candidate around "now" is taken too → force the _n bump.
        fs::write(dest.join("a.jpg"), b"old").unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        for t in (now - 6)..=(now + 6) {
            fs::write(dest.join(format!("a_{t}.jpg")), b"old").unwrap();
        }
        let members = vec!["a.jpg".to_string(), "a.NEF".to_string()];
        let pairs = plan_group_dests(&dest, &members, "a.jpg").unwrap();
        assert_eq!(pairs.len(), 2);
        assert_ne!(pairs[0].1, "a.jpg");
        // Both share one fresh stem and keep their extensions.
        let stem = Path::new(&pairs[0].1)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert!(stem.starts_with("a_"));
        assert!(stem.ends_with("_1"), "expected bump past the taken base name: {stem}");
        assert_eq!(pairs[1].1, format!("{stem}.NEF"));
        // No planned dest is taken.
        assert!(pairs.iter().all(|(_, d)| !dest.join(d).exists()));
        let _ = fs::remove_dir_all(&dir);
    }
}
