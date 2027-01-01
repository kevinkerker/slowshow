//! Speicherorte für den Bild-Cache (E-99: Gerät vs. SD-Karte).
//!
//! Die Merkdatei `cache-location.json` liegt immer im internen `data_dir`,
//! niemals auf der SD-Karte. Fehlt eine gewählte SD-Karte beim Start, wird
//! `missing_sd = true` gemeldet und der interne `imagecache/` nicht still
//! überschrieben.

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Feste Kennung des internen Gerätespeichers.
pub const DEVICE_VOLUME_ID: &str = "device";

/// Name der Merkdatei im internen `data_dir`.
const LOCATION_FILE_NAME: &str = "cache-location.json";

/// Unterverzeichnis des Bild-Caches auf jedem Datenträger.
pub const CACHE_DIR_NAME: &str = "imagecache";

/// Ein verfügbarer Datenträger (internes Gerät oder wechselbare SD-Karte).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageVolume {
    pub id: String,
    pub path: String,
    pub removable: bool,
    pub ready: bool,
    pub label: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

impl StorageVolume {
    /// Cache-Wurzelverzeichnis auf diesem Datenträger.
    pub fn cache_dir(&self) -> PathBuf {
        PathBuf::from(&self.path).join(CACHE_DIR_NAME)
    }
}

/// Persistierte Wahl des Cache-Speicherorts in `data_dir/cache-location.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheLocationFile {
    #[serde(default = "default_device_id")]
    pub volume_id: String,
    #[serde(default)]
    pub last_path: Option<String>,
}

fn default_device_id() -> String {
    DEVICE_VOLUME_ID.to_string()
}

impl Default for CacheLocationFile {
    fn default() -> Self {
        Self {
            volume_id: DEVICE_VOLUME_ID.to_string(),
            last_path: None,
        }
    }
}

/// Aktueller Zustand des Cache-Speichers für das Frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStorageStatus {
    pub current_volume_id: String,
    pub missing_sd: bool,
    pub moving: bool,
    pub cache_bytes: u64,
    pub volumes: Vec<StorageVolume>,
}

/// Fortschritt beim Umzug des Bild-Caches auf einen anderen Datenträger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheMoveProgress {
    pub copied_bytes: u64,
    pub total_bytes: u64,
    pub copied_files: usize,
    pub total_files: usize,
}

/// Liest die Speicherort-Merkdatei aus dem internen `data_dir`.
pub fn load_location(data_dir: &Path) -> CacheLocationFile {
    let path = data_dir.join(LOCATION_FILE_NAME);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("Speicherort-Datei unlesbar, falle auf Gerät zurück: {e}");
            CacheLocationFile::default()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => CacheLocationFile::default(),
        Err(e) => {
            log::warn!("Speicherort-Datei nicht lesbar: {e}");
            CacheLocationFile::default()
        }
    }
}

/// Schreibt die Speicherort-Merkdatei atomar in das interne `data_dir`.
pub fn save_location(data_dir: &Path, loc: &CacheLocationFile) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join(LOCATION_FILE_NAME);
    let tmp = data_dir.join(format!("{LOCATION_FILE_NAME}.tmp"));
    let bytes = serde_json::to_vec_pretty(loc)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, &path)
}

/// Parst die JSON-Antwort von `MainActivity.listStorageVolumes()`.
pub fn parse_volumes_json(raw: &str) -> Option<Vec<StorageVolume>> {
    let parsed: Vec<StorageVolume> = serde_json::from_str(raw).ok()?;
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

/// Ermittelt alle verfügbaren Datenträger (Android über JNI, sonst Desktop-Fallback).
pub fn list_volumes(data_dir: &Path) -> Vec<StorageVolume> {
    #[cfg(target_os = "android")]
    {
        let raw: Option<String> =
            crate::android_bridge::with_activity("Speicherorte", |env, activity| {
                let value = env
                    .call_method(activity, "listStorageVolumes", "()Ljava/lang/String;", &[])?
                    .l()?;
                let s: String = env.get_string(&jni::objects::JString::from(value))?.into();
                Ok(s)
            });
        if let Some(json) = raw {
            if let Some(volumes) = parse_volumes_json(&json) {
                return volumes;
            }
            log::warn!("Antwort von listStorageVolumes unlesbar");
        }
    }

    vec![device_volume_fallback(data_dir)]
}

fn device_volume_fallback(data_dir: &Path) -> StorageVolume {
    let (free_bytes, total_bytes) = disk_space(data_dir);
    StorageVolume {
        id: DEVICE_VOLUME_ID.to_string(),
        path: data_dir.to_string_lossy().into_owned(),
        removable: false,
        ready: true,
        label: "Internal".to_string(),
        free_bytes,
        total_bytes,
    }
}

/// Ermittelt `(free_bytes, total_bytes)` auf Nicht-Android-Systemen (Fallback `0, 0`).
#[cfg(unix)]
fn disk_space(path: &Path) -> (u64, u64) {
    let target = if path.exists() {
        path
    } else {
        path.parent().unwrap_or_else(|| Path::new("/"))
    };
    let Ok(output) = std::process::Command::new("df")
        .args(["-kP"])
        .arg(target)
        .output()
    else {
        return (0, 0);
    };
    if !output.status.success() {
        return (0, 0);
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_df_kp(&text).unwrap_or((0, 0))
}

#[cfg(not(unix))]
fn disk_space(_path: &Path) -> (u64, u64) {
    (0, 0)
}

#[cfg(any(unix, test))]
fn parse_df_kp(output: &str) -> Option<(u64, u64)> {
    // POSIX `df -kP`: Filesystem 1024-blocks Used Available Capacity Mounted-on
    let line = output.lines().nth(1)?;
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 4 {
        return None;
    }
    let total_kb: u64 = cols[1].parse().ok()?;
    let avail_kb: u64 = cols[3].parse().ok()?;
    Some((avail_kb.saturating_mul(1024), total_kb.saturating_mul(1024)))
}

/// Bestimmt beim Start `(cache_dir, volume_id, missing_sd)`.
///
/// Ist ein anderer Datenträger als `"device"` gewählt und dieser fehlt oder ist
/// nicht bereit, liefert die Funktion `missing_sd = true` und verweist **nicht**
/// auf `data_dir/imagecache`.
pub fn resolve_cache_dir(data_dir: &Path, volumes: &[StorageVolume]) -> (PathBuf, String, bool) {
    let loc = load_location(data_dir);
    if loc.volume_id.is_empty() || loc.volume_id == DEVICE_VOLUME_ID {
        return (
            crate::state::image_cache_dir(data_dir),
            DEVICE_VOLUME_ID.to_string(),
            false,
        );
    }

    if let Some(vol) = volumes.iter().find(|v| v.id == loc.volume_id && v.ready) {
        return (vol.cache_dir(), vol.id.clone(), false);
    }

    let fallback_path = loc
        .last_path
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&loc.volume_id));
    (fallback_path, loc.volume_id, true)
}

/// Kopiert den gesamten Cache-Baum (`images/*`, `thumbs/*`, `index.json`) via
/// `.part`-Zwischendatei und atomarem Rename.
///
/// Prüft `cancel` laufend. Bei Abbruch oder IO-Fehler wird `to` wieder entfernt
/// und `from` bleibt vollständig unberührt.
pub fn copy_cache_tree<F>(
    from: &Path,
    to: &Path,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(CacheMoveProgress),
{
    if from == to {
        return Ok(());
    }

    let mut files: Vec<(PathBuf, u64)> = Vec::new();
    for subdir in ["images", "thumbs"] {
        let dir = from.join(subdir);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if ext == "tmp" || ext == "part" {
                        continue;
                    }
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if let Some(name) = path.file_name() {
                    files.push((PathBuf::from(subdir).join(name), size));
                }
            }
        }
    }
    let index_file = from.join("index.json");
    if index_file.is_file() {
        let size = std::fs::metadata(&index_file).map(|m| m.len()).unwrap_or(0);
        files.push((PathBuf::from("index.json"), size));
    }

    let total_files = files.len();
    let total_bytes: u64 = files.iter().map(|(_, sz)| *sz).sum();

    on_progress(CacheMoveProgress {
        copied_bytes: 0,
        total_bytes,
        copied_files: 0,
        total_files,
    });

    let cleanup = |target: &Path| {
        let _ = std::fs::remove_dir_all(target);
    };

    if let Err(e) = std::fs::create_dir_all(to.join("images"))
        .and_then(|_| std::fs::create_dir_all(to.join("thumbs")))
    {
        cleanup(to);
        return Err(format!("Zielverzeichnis nicht anlegbar: {e}"));
    }

    let mut copied_bytes = 0u64;
    let mut copied_files = 0usize;
    let mut buf = vec![0u8; 256 * 1024];

    for (rel, _) in files {
        if cancel.load(Ordering::Relaxed) {
            cleanup(to);
            return Err("Umzug abgebrochen".into());
        }

        let src = from.join(&rel);
        let dst = to.join(&rel);
        let part = dst.with_extension(format!(
            "{}.part",
            dst.extension().and_then(|e| e.to_str()).unwrap_or("bin")
        ));

        let res = (|| -> Result<u64, String> {
            let mut reader = std::fs::File::open(&src)
                .map_err(|e| format!("Lesefehler ({}): {e}", rel.display()))?;
            let mut writer = std::fs::File::create(&part)
                .map_err(|e| format!("Schreibfehler ({}): {e}", rel.display()))?;
            let mut file_copied = 0u64;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Umzug abgebrochen".into());
                }
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| format!("Lesefehler ({}): {e}", rel.display()))?;
                if n == 0 {
                    break;
                }
                writer
                    .write_all(&buf[..n])
                    .map_err(|e| format!("Schreibfehler ({}): {e}", rel.display()))?;
                file_copied += n as u64;
            }
            writer
                .flush()
                .map_err(|e| format!("Schreibfehler ({}): {e}", rel.display()))?;
            drop(writer);
            std::fs::rename(&part, &dst)
                .map_err(|e| format!("Umbenennen fehlgeschlagen ({}): {e}", rel.display()))?;
            Ok(file_copied)
        })();

        match res {
            Ok(n) => {
                copied_bytes += n;
                copied_files += 1;
                on_progress(CacheMoveProgress {
                    copied_bytes,
                    total_bytes,
                    copied_files,
                    total_files,
                });
            }
            Err(err) => {
                cleanup(to);
                return Err(err);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("slowshow-storage-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sd_volume(id: &str, path: &Path, ready: bool) -> StorageVolume {
        StorageVolume {
            id: id.into(),
            path: path.to_string_lossy().into_owned(),
            removable: true,
            ready,
            label: "SD-Karte".into(),
            free_bytes: 10_000_000_000,
            total_bytes: 32_000_000_000,
        }
    }

    #[test]
    fn default_location_resolves_to_internal_device() {
        let dir = TempDir::new("default-loc");
        let volumes = list_volumes(&dir.0);
        let (cache_dir, vol_id, missing) = resolve_cache_dir(&dir.0, &volumes);
        assert_eq!(vol_id, DEVICE_VOLUME_ID);
        assert!(!missing);
        assert_eq!(cache_dir, dir.0.join(CACHE_DIR_NAME));
    }

    #[test]
    fn location_file_roundtrip() {
        let dir = TempDir::new("roundtrip");
        let loc = CacheLocationFile {
            volume_id: "ABCD-1234".into(),
            last_path: Some(
                "/storage/ABCD-1234/Android/data/dev.kerker.slowshow/files/imagecache".into(),
            ),
        };
        save_location(&dir.0, &loc).unwrap();
        let loaded = load_location(&dir.0);
        assert_eq!(loaded, loc);
    }

    #[test]
    fn resolve_returns_sd_when_ready() {
        let dir = TempDir::new("sd-ready");
        let sd_root = dir.0.join("sd");
        save_location(
            &dir.0,
            &CacheLocationFile {
                volume_id: "SD-UUID".into(),
                last_path: Some(sd_root.join(CACHE_DIR_NAME).to_string_lossy().into_owned()),
            },
        )
        .unwrap();

        let volumes = vec![
            device_volume_fallback(&dir.0),
            sd_volume("SD-UUID", &sd_root, true),
        ];
        let (cache_dir, vol_id, missing) = resolve_cache_dir(&dir.0, &volumes);
        assert_eq!(vol_id, "SD-UUID");
        assert!(!missing);
        assert_eq!(cache_dir, sd_root.join(CACHE_DIR_NAME));
    }

    #[test]
    fn resolve_marks_missing_sd_without_falling_back_to_internal() {
        let dir = TempDir::new("sd-missing");
        let internal_cache = dir.0.join(CACHE_DIR_NAME);
        let sd_cache = dir.0.join("sd").join(CACHE_DIR_NAME);
        save_location(
            &dir.0,
            &CacheLocationFile {
                volume_id: "SD-MISSING".into(),
                last_path: Some(sd_cache.to_string_lossy().into_owned()),
            },
        )
        .unwrap();

        let volumes = vec![device_volume_fallback(&dir.0)];
        let (cache_dir, vol_id, missing) = resolve_cache_dir(&dir.0, &volumes);
        assert_eq!(vol_id, "SD-MISSING");
        assert!(missing);
        assert_ne!(cache_dir, internal_cache);
        assert_eq!(cache_dir, sd_cache);
    }

    #[test]
    fn resolve_marks_unready_sd_as_missing() {
        let dir = TempDir::new("sd-unready");
        let sd_root = dir.0.join("sd");
        save_location(
            &dir.0,
            &CacheLocationFile {
                volume_id: "SD-UUID".into(),
                last_path: Some(sd_root.join(CACHE_DIR_NAME).to_string_lossy().into_owned()),
            },
        )
        .unwrap();

        let volumes = vec![
            device_volume_fallback(&dir.0),
            sd_volume("SD-UUID", &sd_root, false),
        ];
        let (_, vol_id, missing) = resolve_cache_dir(&dir.0, &volumes);
        assert_eq!(vol_id, "SD-UUID");
        assert!(missing);
    }

    #[test]
    fn parse_volumes_json_handles_valid_and_invalid_payloads() {
        let json = r#"[
            {"id":"device","path":"/data/files","removable":false,"ready":true,"label":"Internal","freeBytes":1000,"totalBytes":2000},
            {"id":"1234-5678","path":"/storage/1234-5678/files","removable":true,"ready":true,"label":"SD Card","freeBytes":5000,"totalBytes":8000}
        ]"#;
        let parsed = parse_volumes_json(json).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, DEVICE_VOLUME_ID);
        assert_eq!(parsed[1].id, "1234-5678");
        assert!(parsed[1].removable);
        assert_eq!(parsed[1].free_bytes, 5000);

        assert!(parse_volumes_json("[]").is_none());
        assert!(parse_volumes_json("not json").is_none());
    }

    #[test]
    fn parse_df_kp_extracts_free_and_total() {
        let sample = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s1 482797652 200000000 100000000 67% /System/Volumes/Data\n";
        let (free, total) = parse_df_kp(sample).unwrap();
        assert_eq!(free, 100_000_000 * 1024);
        assert_eq!(total, 482_797_652 * 1024);
    }

    #[test]
    fn copy_cache_tree_copies_all_files_and_reports_progress() {
        let dir = TempDir::new("copy-ok");
        let from = dir.0.join("from");
        let to = dir.0.join("to");
        std::fs::create_dir_all(from.join("images")).unwrap();
        std::fs::create_dir_all(from.join("thumbs")).unwrap();
        std::fs::write(from.join("images/a.jpg"), vec![1u8; 1024]).unwrap();
        std::fs::write(from.join("images/b.video"), vec![2u8; 2048]).unwrap();
        std::fs::write(from.join("thumbs/a.jpg"), vec![3u8; 256]).unwrap();
        std::fs::write(from.join("index.json"), b"{\"entries\":{}}").unwrap();
        // Temp-Dateien werden ignoriert.
        std::fs::write(from.join("images/stale.tmp"), b"ignored").unwrap();

        let cancel = AtomicBool::new(false);
        let events: Mutex<Vec<CacheMoveProgress>> = Mutex::new(Vec::new());
        copy_cache_tree(&from, &to, &cancel, |p| {
            events.lock().unwrap().push(p);
        })
        .unwrap();

        assert_eq!(std::fs::read(to.join("images/a.jpg")).unwrap().len(), 1024);
        assert_eq!(
            std::fs::read(to.join("images/b.video")).unwrap().len(),
            2048
        );
        assert_eq!(std::fs::read(to.join("thumbs/a.jpg")).unwrap().len(), 256);
        assert_eq!(
            std::fs::read(to.join("index.json")).unwrap(),
            b"{\"entries\":{}}"
        );
        assert!(!to.join("images/stale.tmp").exists());
        // Quelle bleibt unberührt.
        assert!(from.join("index.json").exists());

        let log = events.lock().unwrap();
        assert_eq!(log.first().unwrap().copied_files, 0);
        assert_eq!(log.first().unwrap().total_files, 4);
        let last = log.last().unwrap();
        assert_eq!(last.copied_files, 4);
        assert_eq!(last.copied_bytes, last.total_bytes);
    }

    #[test]
    fn copy_cache_tree_cleans_target_on_cancel_and_keeps_source() {
        let dir = TempDir::new("copy-cancel");
        let from = dir.0.join("from");
        let to = dir.0.join("to");
        std::fs::create_dir_all(from.join("images")).unwrap();
        std::fs::write(from.join("images/a.jpg"), vec![7u8; 512]).unwrap();
        std::fs::write(from.join("index.json"), b"{}").unwrap();

        let cancel = AtomicBool::new(true);
        let err = copy_cache_tree(&from, &to, &cancel, |_| {}).unwrap_err();
        assert!(err.contains("abgebrochen"));
        assert!(!to.exists(), "Ziel muss bei Abbruch aufgeräumt werden");
        assert!(from.join("images/a.jpg").exists(), "Quelle bleibt intakt");
        assert!(from.join("index.json").exists(), "Quelle bleibt intakt");
    }
}
