//! Synchronisierung entfernter Quellen in den lokalen Cache (FA-26, FA-28, NF-14).
//!
//! Der Ablauf ist zweigeteilt, damit die Entscheidungslogik ohne Server prüfbar
//! bleibt: [`plan`] entscheidet rein rechnerisch, was zu tun ist, und
//! [`sync_source`] führt es aus.
//!
//! Sperrdisziplin: der Cache-Mutex wird nur für kurze Index-Zugriffe gehalten,
//! niemals über einen `await` hinweg. Andernfalls blockierte ein langsamer NAS
//! die Diashow — die genau denselben Cache liest.

use crate::cache::{Cache, DeltaState};
use crate::decode::{self, DecodeError};
use crate::model::{CacheConfig, Source};
use crate::sources::{DavError, FolderFilter, Listing, RemoteClient, RemoteFile};
use std::collections::HashSet;
use std::sync::Mutex;

/// Zwischenstand eines laufenden Syncs.
///
/// Ohne diesen Rückkanal wäre die Oberfläche während eines Laufs über tausende
/// Bilder stumm — der Nutzer könnte nicht unterscheiden, ob synchronisiert wird
/// oder etwas hängt.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncProgress {
    pub source_id: String,
    pub source_name: String,
    /// Bereits abgearbeitete Dateien.
    pub done: usize,
    /// Insgesamt zu ladende Dateien. 0, solange noch gelistet wird.
    pub total: usize,
    /// Davon tatsächlich im Cache abgelegt.
    pub stored: usize,
    /// Zuletzt bearbeiteter Pfad.
    pub current: String,
}

/// Ergebnis eines Sync-Laufs — wird dem Frontend als Statusmeldung gereicht.
#[derive(Debug, Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub source_id: String,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    /// An der Quelle gelöschte Bilder, die aus dem Cache entfernt wurden.
    pub removed: usize,
    /// HEIC/Video und Bilder unter der Mindestauflösung (FA-09, FA-29, E-07).
    pub skipped: usize,
    pub failed: usize,
    /// Vom Ringpuffer verdrängte Bilder (FA-27).
    pub evicted: usize,
    /// Die Quelle war größer als die Obergrenzen — Liste unvollständig.
    pub truncated: bool,
    pub error: Option<String>,
    /// Grund des ersten Fehlschlags, mit dem Schritt davor ("Lesen: …").
    ///
    /// Ohne ihn stand am Rahmen eines Testers nur „1387 fehlgeschlagen" — der
    /// Grund lag im App-Log, an das ohne adb niemand herankommt. Einer genuegt:
    /// scheitern alle, scheitern sie fast immer am selben. Ohne Dateinamen,
    /// denn der Text geht in den Diagnosebericht.
    pub first_failure: Option<String>,
    /// Angeschaltete Unterordner, die es an der Quelle nicht gibt (E-70).
    ///
    /// Vorher ergab ein vertippter oder umbenannter Ordner still 0 Fotos.
    pub missing_subfolders: Vec<String>,
    /// Sync wurde wegen erreichtem Cache-Limit angehalten (E-103).
    #[serde(default)]
    pub cache_full: bool,
}

impl SyncReport {
    pub fn for_source(id: &str) -> Self {
        Self {
            source_id: id.to_string(),
            ..Default::default()
        }
    }

    /// Hat der Lauf den Bildbestand verändert? Nur dann muss die Playlist neu
    /// gebaut werden (FA-28: neue Bilder ohne App-Neustart).
    pub fn changed_anything(&self) -> bool {
        self.added + self.updated + self.removed + self.evicted > 0
    }

    /// Zaehlt einen Fehlschlag und behaelt den ersten Grund.
    pub fn fail(&mut self, stage: &str, cause: impl std::fmt::Display) {
        self.failed += 1;
        if self.first_failure.is_none() {
            self.first_failure = Some(format!("{stage}: {cause}"));
        }
    }

    /// Zaehlt ein gescheitertes Ablegen. `true` heisst: der Lauf muss enden.
    ///
    /// Bei vollem Speicher scheitert jede weitere Datei genauso — gemessen am
    /// Emulator, 12 von 12. Weiterzulaufen dekodierte jedes Bild umsonst, und
    /// ohne `error` meldete die Oberflaeche den Totalausfall als Erfolg (E-69).
    pub fn fail_store(&mut self, e: &crate::cache::CacheError) -> bool {
        if e.is_cache_full() {
            self.cache_full = true;
            self.error = Some(CACHE_FULL.into());
            return true;
        }
        self.fail("Ablegen", e);
        if e.is_storage_full() {
            self.error = Some(STORAGE_FULL.into());
            return true;
        }
        false
    }

    /// Zaehlt ein gescheitertes Lesen. `true` heisst: der Lauf muss enden (E-71).
    ///
    /// Ein verlorener Zugriff (`DavError::Access`) endet sofort — jede weitere
    /// Datei scheiterte genauso. Sonst endet der Lauf nach
    /// [`READ_FAILURE_LIMIT`] Fehlern derselben Art in Folge: vorher lief ein
    /// Testgeraet 1387 Dateien einzeln in dieselbe Sperre.
    pub fn fail_read(&mut self, e: &DavError, streak: &mut ReadStreak) -> bool {
        self.fail("Lesen", e);
        if matches!(e, DavError::Access(_)) {
            self.error = Some(e.to_string());
            return true;
        }
        if streak.push(e) >= READ_FAILURE_LIMIT {
            self.error = Some(format!(
                "Abgebrochen nach {READ_FAILURE_LIMIT} gleichen Lesefehlern in Folge — {e}"
            ));
            return true;
        }
        false
    }
}

/// Lesefehler derselben Art in Folge, nach denen ein Lauf endet (E-71).
///
/// Zehn ohne ein einziges gelesenes Bild dazwischen sind kein Pech mehr,
/// sondern eine Ursache, die fuer den Rest genauso gilt. Der naechste Takt
/// versucht es erneut, weil `last_sync` ungestempelt bleibt.
pub const READ_FAILURE_LIMIT: usize = 10;

/// Serie gleichartiger Lesefehler (E-71).
///
/// Verglichen wird die Art des Fehlers, nicht der Text: die Meldungen des
/// SAF-Plugins nennen die Adresse der Datei und unterscheiden sich deshalb
/// bei jeder.
#[derive(Default)]
pub struct ReadStreak {
    kind: Option<std::mem::Discriminant<DavError>>,
    count: usize,
}

impl ReadStreak {
    /// Nimmt einen Fehler auf und liefert die Laenge der Serie.
    pub fn push(&mut self, e: &DavError) -> usize {
        let kind = std::mem::discriminant(e);
        if self.kind == Some(kind) {
            self.count += 1;
        } else {
            self.kind = Some(kind);
            self.count = 1;
        }
        self.count
    }

    /// Ein gelesenes Bild beendet die Serie.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Meldung, wenn der Speicher des Tablets voll ist (E-69).
pub const STORAGE_FULL: &str =
    "Speicher des Tablets voll — Platz schaffen oder die Cache-Groesse verringern, dann erneut abgleichen";

/// Meldung, wenn das konfigurierte Cache-Limit erreicht ist (E-103).
pub const CACHE_FULL: &str =
    "Cache-Limit erreicht — deaktiviere eine Quelle oder erhöhe die Cache-Größe in den Einstellungen";

/// Was ein Sync-Lauf tun muss.
#[derive(Debug, Default)]
pub struct SyncPlan {
    /// Dateien, die geladen werden müssen (neu oder geändert).
    pub to_fetch: Vec<RemoteFile>,
    /// Wie viele davon neu sind — der Rest sind Aktualisierungen.
    pub new_count: usize,
    pub unchanged: usize,
    /// Alle an der Quelle vorhandenen Pfade — Grundlage für das Aufräumen.
    pub seen: HashSet<String>,
}

/// Entscheidet anhand des Cache-Index, was zu laden ist (NF-14).
///
/// Reine Funktion ohne IO — hier steckt die Logik, die der Delta-Sync
/// tatsächlich braucht, und genau die ist ohne NAS testbar.
pub fn plan(cache: &Cache, source_id: &str, files: &[RemoteFile]) -> SyncPlan {
    let index = cache.index();
    let mut plan = SyncPlan::default();

    for f in files {
        plan.seen.insert(f.rel_path.clone());
        match index.delta_state(source_id, &f.rel_path, f.etag.as_deref(), f.size, f.mtime) {
            DeltaState::Unchanged => plan.unchanged += 1,
            DeltaState::New => {
                plan.new_count += 1;
                plan.to_fetch.push(f.clone());
            }
            DeltaState::Changed => plan.to_fetch.push(f.clone()),
        }
    }
    plan
}

/// Synchronisiert eine entfernte Quelle vollständig.
///
/// `protected` enthält die aktuell angezeigten und vorgeladenen Bilder; sie
/// dürfen vom Ringpuffer nicht verdrängt werden (FA-27, FA-31).
/// `on_progress` wird nach jeder Datei gerufen — **niemals** während eine Sperre
/// gehalten wird, damit der Rückruf selbst auf den Cache zugreifen darf
/// (die Playlist wird von dort aus zwischendurch neu gebaut).
///
/// `Send + Sync` ist Pflicht: der Rückruf lebt über `await`-Punkte hinweg, und
/// ohne die Schranke wäre die gesamte Future nicht mehr `Send` — Tauri kann
/// sie dann nicht auf dem Async-Runtime ausführen.
#[allow(clippy::too_many_arguments)]
pub async fn sync_source(
    source: &Source,
    client: &RemoteClient,
    cache: &Mutex<Cache>,
    cfg: &CacheConfig,
    include_videos: bool,
    max_video_bytes: u64,
    enabled_sources: &HashSet<String>,
    protected: &HashSet<String>,
    now: i64,
    on_progress: &(dyn Fn(SyncProgress) + Send + Sync),
) -> SyncReport {
    let mut report = SyncReport::for_source(&source.id);

    let listing: Listing = match client.list(&FolderFilter::of(source)).await {
        Ok(l) => l,
        Err(e) => {
            // FA-26: ein Fehler beim Sync darf die Diashow nicht anhalten —
            // sie läuft aus dem Cache weiter.
            log::warn!("Sync von '{}' fehlgeschlagen: {e}", source.name);
            report.error = Some(e.to_string());
            return report;
        }
    };

    log::info!(
        "'{}': {} Bilddatei(en) gefunden, {} uebersprungen",
        source.name,
        listing.files.len(),
        listing.skipped.len()
    );
    report.truncated = listing.truncated;
    report.missing_subfolders = listing.missing_subfolders.clone();
    for path in &listing.missing_subfolders {
        log::warn!("'{}': Unterordner '{path}' nicht gefunden", source.name);
    }
    report.skipped += listing.skipped.len();
    for path in &listing.skipped {
        // FA-09: übersprungene HEIC-Dateien werden im Log vermerkt.
        log::info!(
            "'{}': übersprungen (nicht unterstütztes Format): {path}",
            source.name
        );
    }

    // Videos filtern nach `include_videos` und `max_video_bytes` (FA-11, E-88).
    let mut eligible_files = Vec::with_capacity(listing.files.len());
    for f in listing.files {
        if decode::classify(&f.file_name) == decode::FileClass::Video {
            if !include_videos {
                report.skipped += 1;
                continue;
            }
            if let Some(size) = f.size {
                if size > max_video_bytes {
                    log::info!(
                        "'{}': Video übersprungen (zu groß: {} > {} Bytes): {}",
                        source.name,
                        size,
                        max_video_bytes,
                        f.rel_path
                    );
                    report.skipped += 1;
                    continue;
                }
            }
        }
        eligible_files.push(f);
    }

    // Planung unter kurzer Sperre.
    let plan = {
        let guard = cache.lock().expect("Cache-Mutex vergiftet");
        plan(&guard, &source.id, &eligible_files)
    };
    report.unchanged = plan.unchanged;

    let total = plan.to_fetch.len();
    let mut stored_count = 0usize;
    let mut fetched_new = 0usize;
    let mut read_streak = ReadStreak::default();

    for (index, file) in plan.to_fetch.iter().enumerate() {
        // E-103: Ist der Cache bereits voll und nichts mehr aus deaktivierten
        // Quellen / ausgeschlossenen Bildern freigebbar, sofort vor dem
        // Download abbrechen statt Netzwerk und CPU zu verschwenden.
        {
            let mut guard = cache.lock().expect("Cache-Mutex vergiftet");
            let existing = guard.index().by_source_path(&source.id, &file.rel_path);
            let is_new_file = existing.is_none() || existing.is_some_and(|e| !e.cached);
            if is_new_file && guard.index().total_bytes() >= cfg.max_bytes {
                let reclaimed = guard.reclaim_for_limit(
                    cfg.max_bytes.saturating_sub(1),
                    enabled_sources,
                    protected,
                );
                report.evicted += reclaimed;
                if guard.index().total_bytes() >= cfg.max_bytes {
                    report.cache_full = true;
                    report.error = Some(CACHE_FULL.into());
                    log::info!(
                        "'{}': Cache-Limit ({} Bytes) erreicht — Sync angehalten",
                        source.name,
                        cfg.max_bytes
                    );
                    break;
                }
            }
        }

        // Zu Beginn der Runde melden, nicht am Ende: die Schleife verlässt
        // jeden Fehlerfall per `continue`. Am Ende gemeldet bliebe die Anzeige
        // bei einem Ordner voller HEIC-Dateien scheinbar stehen, obwohl
        // gearbeitet wird.
        on_progress(SyncProgress {
            source_id: source.id.clone(),
            source_name: source.name.clone(),
            done: index,
            total,
            stored: stored_count,
            current: file.rel_path.clone(),
        });

        // Download außerhalb jeder Sperre.
        let bytes = match client
            .fetch(file, cfg.target_width, cfg.target_height)
            .await
        {
            Ok(b) => {
                read_streak.reset();
                b
            }
            Err(e) => {
                log::warn!(
                    "'{}': {} konnte nicht geladen werden: {e}",
                    source.name,
                    file.rel_path
                );
                if report.fail_read(&e, &mut read_streak) {
                    log::warn!(
                        "'{}': Abgleich nach {} von {total} Dateien abgebrochen",
                        source.name,
                        index + 1
                    );
                    break;
                }
                continue;
            }
        };

        // Laenge gegen die Auflistung pruefen, bevor dekodiert wird. Ein
        // abgebrochener Download hiess vorher "nicht dekodierbar": der Fehler
        // stand beim Bild statt beim Netz, und erst der Decoder fand ihn —
        // gemessen an einem Panorama mit 15 131 von 65 383 Bytes (E-45). Als
        // Fehlschlag gezaehlt bleibt die Datei ausserhalb des Index und wird
        // beim naechsten Lauf erneut geholt.
        if client.checks_transfer_length() && !transfer_complete(file.size, bytes.len()) {
            log::warn!(
                "'{}': {} unvollstaendig uebertragen: {} von {} Bytes",
                source.name,
                file.rel_path,
                bytes.len(),
                file.size.unwrap_or(0)
            );
            report.fail(
                "Unvollstaendig",
                format!("{} von {} Bytes", bytes.len(), file.size.unwrap_or(0)),
            );
            continue;
        }

        let is_video = decode::classify(&file.file_name) == decode::FileClass::Video;
        let existing_id = {
            let guard = cache.lock().expect("Cache-Mutex vergiftet");
            guard
                .index()
                .by_source_path(&source.id, &file.rel_path)
                .map(|e| (e.id.clone(), e.cached))
        };
        let was_new = existing_id.as_ref().map(|(_, c)| !*c).unwrap_or(true);
        let replacing_id = existing_id.as_ref().map(|(id, _)| id.as_str());

        let stored = if is_video {
            if bytes.len() as u64 > max_video_bytes {
                log::info!(
                    "'{}': Video übersprungen (zu groß: {} > {} Bytes): {}",
                    source.name,
                    bytes.len(),
                    max_video_bytes,
                    file.rel_path
                );
                report.skipped += 1;
                continue;
            }
            let mime = decode::video_mime_type(&file.file_name).unwrap_or("video/mp4");
            let mut guard = cache.lock().expect("Cache-Mutex vergiftet");
            match guard.ensure_space_for(
                bytes.len() as u64,
                replacing_id,
                cfg.max_bytes,
                enabled_sources,
                protected,
            ) {
                Ok(n) => {
                    report.evicted += n;
                    guard.store_video(
                        &source.id,
                        &file.rel_path,
                        &file.file_name,
                        &bytes,
                        mime,
                        file.etag.clone(),
                        file.size,
                        file.mtime,
                        now,
                    )
                }
                Err(e) => Err(e),
            }
        } else {
            // NF-13: Dekodierung und Skalierung im Rust-Prozess, nicht in der WebView.
            // Auf einem Arbeitsthread, damit die Rechenarbeit nicht den Async-Lauf
            // belegt, auf dem auch die zweite Quelle und die Anzeige haengen (E-43).
            let prepared = match decode::prepare_off_thread(
                bytes,
                cfg.target_width,
                cfg.target_height,
                cfg.jpeg_quality,
                source.min_width,
                source.min_height,
            )
            .await
            {
                Ok(p) => p,
                Err(DecodeError::Unsupported(what)) => {
                    log::info!("'{}': {} übersprungen ({what})", source.name, file.rel_path);
                    report.skipped += 1;
                    continue;
                }
                Err(DecodeError::TooSmall { width, height }) => {
                    log::debug!(
                        "'{}': {} unter Mindestauflösung ({width}x{height})",
                        source.name,
                        file.rel_path
                    );
                    report.skipped += 1;
                    continue;
                }
                Err(e) => {
                    log::warn!(
                        "'{}': {} nicht dekodierbar: {e}",
                        source.name,
                        file.rel_path
                    );
                    report.fail("Dekodieren", &e);
                    continue;
                }
            };

            let mut guard = cache.lock().expect("Cache-Mutex vergiftet");
            match guard.ensure_space_for(
                prepared.bytes.len() as u64,
                replacing_id,
                cfg.max_bytes,
                enabled_sources,
                protected,
            ) {
                Ok(n) => {
                    report.evicted += n;
                    guard.store(
                        &source.id,
                        &file.rel_path,
                        &file.file_name,
                        prepared,
                        file.etag.clone(),
                        file.size,
                        file.mtime,
                        now,
                    )
                }
                Err(e) => Err(e),
            }
        };

        match stored {
            Ok(_) if was_new => {
                report.added += 1;
                fetched_new += 1;
                stored_count += 1;
            }
            Ok(_) => {
                report.updated += 1;
                stored_count += 1;
            }
            Err(e) => {
                log::error!(
                    "'{}': {} nicht speicherbar: {e}",
                    source.name,
                    file.rel_path
                );
                if report.fail_store(&e) {
                    break;
                }
            }
        }

        // Zweite Meldung nach dem Ablegen: erst hier stimmt `stored`, und der
        // Rückruf baut daran die Playlist mit. Außerhalb jeder Sperre — hier
        // gehalten wäre es ein Deadlock, weil der Rückruf den Cache braucht.
        on_progress(SyncProgress {
            source_id: source.id.clone(),
            source_name: source.name.clone(),
            done: index + 1,
            total,
            stored: stored_count,
            current: file.rel_path.clone(),
        });
    }
    debug_assert!(fetched_new <= plan.new_count);

    // Aufräumen und Warm-Cache-Limit — nur wenn die Liste vollständig war,
    // sonst würden abgeschnittene Ergebnisse fälschlich als „gelöscht" gelten.
    let mut guard = cache.lock().expect("Cache-Mutex vergiftet");
    if !listing.truncated {
        report.removed = guard.remove_missing(&source.id, &plan.seen);
    }
    report.evicted += guard.reclaim_for_limit(cfg.max_bytes, enabled_sources, protected);
    if let Err(e) = guard.flush() {
        log::error!("Cache-Index konnte nicht geschrieben werden: {e}");
    }

    report
}

/// Ist eine Uebertragung vollstaendig angekommen?
///
/// Ohne bekannte Groesse — und bei einer gemeldeten Null, wie sie manche
/// WebDAV-Server fuer externe Speicher liefern — gilt sie als vollstaendig;
/// dann bleibt der Decoder die einzige Pruefung. Sonst landete eine Datei mit
/// falsch gemeldeter Groesse nie im Cache.
pub fn transfer_complete(expected: Option<u64>, got: usize) -> bool {
    match expected {
        Some(n) if n > 0 => n == got as u64,
        _ => true,
    }
}

/// Nimmt ein Bild einer lokalen SAF-Quelle entgegen (FA-20).
///
/// Wird vom Frontend aufgerufen, weil das Storage Access Framework nur über die
/// Android-Brücke erreichbar ist (R-06). Die Bytes durchlaufen ab hier exakt
/// denselben Weg wie entfernte Quellen — dekodieren, skalieren, ablegen —,
/// sodass auch lokale Bilder displaygerecht im Cache landen (NF-12).
#[allow(clippy::too_many_arguments)]
pub fn ingest_local(
    cache: &Mutex<Cache>,
    source: &Source,
    rel_path: &str,
    file_name: &str,
    bytes: &[u8],
    mtime: Option<i64>,
    cfg: &CacheConfig,
    now: i64,
) -> Result<bool, String> {
    let prepared = match decode::prepare(
        bytes,
        cfg.target_width,
        cfg.target_height,
        cfg.jpeg_quality,
        source.min_width,
        source.min_height,
    ) {
        Ok(p) => p,
        Err(DecodeError::Unsupported(what)) => {
            log::info!("'{}': {rel_path} übersprungen ({what})", source.name);
            return Ok(false);
        }
        Err(DecodeError::TooSmall { .. }) => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };

    let mut guard = cache
        .lock()
        .map_err(|_| "Cache-Mutex vergiftet".to_string())?;
    guard
        .store(
            &source.id,
            rel_path,
            file_name,
            prepared,
            None,
            Some(bytes.len() as u64),
            mtime,
            now,
        )
        .map(|_| true)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::Prepared;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("slowshow-sync-{name}-{}", std::process::id()));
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

    fn file(path: &str, etag: Option<&str>, size: Option<u64>, mtime: Option<i64>) -> RemoteFile {
        RemoteFile {
            rel_path: path.into(),
            file_name: path.rsplit('/').next().unwrap().into(),
            etag: etag.map(|s| s.to_string()),
            size,
            mtime,
            file_id: None,
            local_uri: None,
        }
    }

    fn prepared(size: usize) -> Prepared {
        Prepared {
            bytes: vec![1u8; size],
            width: 1920,
            height: 1080,
            taken_at: None,
            latitude: None,
            longitude: None,
            focal_x: None,
            focal_y: None,
        }
    }

    #[test]
    fn abgeschnittene_uebertragung_faellt_vor_dem_dekodieren_auf_e_45() {
        // Das Panorama vom Geraet: 15 131 von 65 383 Bytes.
        assert!(!transfer_complete(Some(65_383), 15_131));
        assert!(transfer_complete(Some(65_383), 65_383));
    }

    #[test]
    fn uebertragung_gilt_ohne_verlaessliche_groesse_als_vollstaendig() {
        // Sonst landete eine Datei mit unbekannter oder als 0 gemeldeter
        // Groesse nie im Cache.
        assert!(transfer_complete(None, 4_096));
        assert!(transfer_complete(Some(0), 4_096));
    }

    #[test]
    fn fehlschlag_behaelt_den_ersten_grund() {
        let mut r = SyncReport::for_source("s");
        r.fail("Lesen", "Datei nicht lesbar: permission denied");
        r.fail("Dekodieren", "kaputt");
        assert_eq!(r.failed, 2);
        assert_eq!(
            r.first_failure.as_deref(),
            Some("Lesen: Datei nicht lesbar: permission denied")
        );
    }

    #[test]
    fn verlorener_zugriff_beendet_den_lauf_sofort_e_71() {
        let mut r = SyncReport::for_source("s");
        let mut streak = ReadStreak::default();
        let gesperrt = DavError::Access("gesperrt".into());
        assert!(r.fail_read(&gesperrt, &mut streak), "der Lauf muss enden");
        assert_eq!(r.failed, 1);
        assert_eq!(r.error.as_deref(), Some("gesperrt"));
    }

    #[test]
    fn gleiche_lesefehler_in_folge_beenden_den_lauf_e_71() {
        let mut r = SyncReport::for_source("s");
        let mut streak = ReadStreak::default();
        // Unterschiedlicher Text, gleiche Art — wie beim SAF-Plugin, das die
        // Adresse jeder Datei nennt.
        for i in 1..READ_FAILURE_LIMIT {
            let e = DavError::Url(format!("Datei nicht lesbar: content://x/{i}"));
            assert!(
                !r.fail_read(&e, &mut streak),
                "Fehler {i} laesst weiterlaufen"
            );
        }
        let e = DavError::Url("Datei nicht lesbar: content://x/letzte".into());
        assert!(r.fail_read(&e, &mut streak), "der zehnte beendet den Lauf");
        assert_eq!(r.failed, READ_FAILURE_LIMIT);
        let text = r.error.unwrap();
        assert!(text.contains("10 gleichen Lesefehlern"), "{text}");
        assert!(text.contains("Datei nicht lesbar"), "der Grund steht dabei");
    }

    #[test]
    fn ein_gelesenes_bild_oder_ein_anderer_fehler_beendet_die_serie_e_71() {
        let mut streak = ReadStreak::default();
        let url = DavError::Url("x".into());
        assert_eq!(streak.push(&url), 1);
        assert_eq!(streak.push(&url), 2);
        streak.reset();
        assert_eq!(streak.push(&url), 1);
        assert_eq!(streak.push(&DavError::Status { status: 404 }), 1);
        assert_eq!(streak.push(&url), 1);
    }

    #[test]
    fn voller_speicher_beendet_den_lauf_mit_fehler_e_69() {
        let mut r = SyncReport::for_source("s");
        let voll = crate::cache::CacheError::Io(std::io::ErrorKind::StorageFull.into());
        assert!(r.fail_store(&voll), "der Lauf muss enden");
        assert_eq!(r.failed, 1);
        assert_eq!(r.error.as_deref(), Some(STORAGE_FULL));

        let mut r = SyncReport::for_source("s");
        let anderes = crate::cache::CacheError::Io(std::io::ErrorKind::PermissionDenied.into());
        assert!(
            !r.fail_store(&anderes),
            "ein Einzelfehler laesst den Lauf weiterlaufen"
        );
        assert!(r.error.is_none());
        assert!(r.first_failure.unwrap().starts_with("Ablegen:"));
    }

    #[test]
    fn plan_laedt_beim_erstlauf_alles() {
        let dir = TempDir::new("plan-first");
        let cache = Cache::open(&dir.0).unwrap();
        let files = vec![
            file("1.jpg", Some("a"), Some(10), Some(1)),
            file("2.jpg", None, None, None),
        ];

        let p = plan(&cache, "s1", &files);
        assert_eq!(p.to_fetch.len(), 2);
        assert_eq!(p.new_count, 2);
        assert_eq!(p.unchanged, 0);
        assert_eq!(p.seen.len(), 2);
    }

    #[test]
    fn plan_ueberspringt_unveraenderte_dateien_nf_14() {
        let dir = TempDir::new("plan-delta");
        let mut cache = Cache::open(&dir.0).unwrap();
        cache
            .store(
                "s1",
                "1.jpg",
                "1.jpg",
                prepared(100),
                Some("a".into()),
                Some(10),
                Some(1),
                0,
            )
            .unwrap();

        let files = vec![file("1.jpg", Some("a"), Some(10), Some(1))];
        let p = plan(&cache, "s1", &files);

        assert!(p.to_fetch.is_empty(), "gleiches ETag -> kein Download");
        assert_eq!(p.unchanged, 1);
    }

    #[test]
    fn plan_erkennt_geaenderte_dateien() {
        let dir = TempDir::new("plan-changed");
        let mut cache = Cache::open(&dir.0).unwrap();
        cache
            .store(
                "s1",
                "1.jpg",
                "1.jpg",
                prepared(100),
                Some("alt".into()),
                Some(10),
                Some(1),
                0,
            )
            .unwrap();

        let p = plan(
            &cache,
            "s1",
            &[file("1.jpg", Some("neu"), Some(99), Some(2))],
        );
        assert_eq!(p.to_fetch.len(), 1);
        assert_eq!(p.new_count, 0, "eine Aktualisierung ist kein Neuzugang");
    }

    #[test]
    fn plan_trennt_quellen_voneinander() {
        let dir = TempDir::new("plan-sources");
        let mut cache = Cache::open(&dir.0).unwrap();
        cache
            .store(
                "s1",
                "1.jpg",
                "1.jpg",
                prepared(100),
                Some("a".into()),
                None,
                None,
                0,
            )
            .unwrap();

        // Gleicher Pfad, andere Quelle -> muss geladen werden.
        let p = plan(&cache, "s2", &[file("1.jpg", Some("a"), None, None)]);
        assert_eq!(p.to_fetch.len(), 1);
        assert_eq!(p.new_count, 1);
    }

    #[test]
    fn plan_sammelt_alle_pfade_fuer_das_aufraeumen() {
        let dir = TempDir::new("plan-seen");
        let cache = Cache::open(&dir.0).unwrap();
        let files = vec![
            file("a/1.jpg", None, None, None),
            file("b/2.jpg", None, None, None),
        ];
        let p = plan(&cache, "s1", &files);
        assert!(p.seen.contains("a/1.jpg"));
        assert!(p.seen.contains("b/2.jpg"));
    }

    #[test]
    fn report_erkennt_ob_sich_etwas_geaendert_hat() {
        let mut r = SyncReport::for_source("s");
        r.unchanged = 100;
        assert!(!r.changed_anything(), "nur unveraendert -> Playlist bleibt");

        r.added = 1;
        assert!(r.changed_anything());

        let mut r2 = SyncReport::for_source("s");
        r2.removed = 1;
        assert!(r2.changed_anything());
    }

    #[test]
    fn ingest_local_legt_bild_im_cache_ab_fa_20() {
        let dir = TempDir::new("ingest");
        let cache = Mutex::new(Cache::open(&dir.0).unwrap());
        let source = local_source();

        // Echtes JPEG erzeugen, damit der Dekodierpfad durchlaufen wird.
        let jpeg = test_jpeg(400, 300);
        let cfg = CacheConfig::default();
        let ok = ingest_local(
            &cache,
            &source,
            "DCIM/1.jpg",
            "1.jpg",
            &jpeg,
            Some(5),
            &cfg,
            100,
        )
        .unwrap();

        assert!(ok);
        let guard = cache.lock().unwrap();
        let e = guard
            .index()
            .by_source_path("lokal", "DCIM/1.jpg")
            .expect("Eintrag erwartet");
        assert_eq!(e.file_name, "1.jpg");
        assert_eq!(e.remote_mtime, Some(5));
    }

    #[test]
    fn ingest_local_ueberspringt_heic_ohne_fehler_fa_09() {
        let dir = TempDir::new("ingest-heic");
        let cache = Mutex::new(Cache::open(&dir.0).unwrap());
        let mut heic = vec![0, 0, 0, 0x18];
        heic.extend_from_slice(b"ftypheic");
        heic.extend_from_slice(b"0000");

        let ok = ingest_local(
            &cache,
            &local_source(),
            "1.HEIC",
            "1.HEIC",
            &heic,
            None,
            &CacheConfig::default(),
            0,
        )
        .unwrap();
        assert!(!ok, "uebersprungen, aber kein Fehler");
        assert_eq!(cache.lock().unwrap().index().len(), 0);
    }

    #[test]
    fn ingest_local_haelt_die_mindestaufloesung_ein_fa_29() {
        let dir = TempDir::new("ingest-small");
        let cache = Mutex::new(Cache::open(&dir.0).unwrap());
        let mut source = local_source();
        source.min_width = 1024;
        source.min_height = 768;

        let ok = ingest_local(
            &cache,
            &source,
            "klein.jpg",
            "klein.jpg",
            &test_jpeg(320, 240),
            None,
            &CacheConfig::default(),
            0,
        )
        .unwrap();
        assert!(!ok);
    }

    #[test]
    fn ingest_local_meldet_kaputte_datei_als_fehler() {
        let dir = TempDir::new("ingest-broken");
        let cache = Mutex::new(Cache::open(&dir.0).unwrap());
        let r = ingest_local(
            &cache,
            &local_source(),
            "1.jpg",
            "1.jpg",
            b"kein bild",
            None,
            &CacheConfig::default(),
            0,
        );
        assert!(r.is_err());
    }

    #[test]
    fn fail_store_setzt_cache_full_und_bricht_lauf_ab_e_103() {
        let mut r = SyncReport::for_source("s1");
        assert!(r.fail_store(&crate::cache::CacheError::CacheFull));
        assert!(r.cache_full);
        assert_eq!(r.error.as_deref(), Some(CACHE_FULL));
        assert_eq!(r.failed, 0);
    }

    // ── Hilfen ──────────────────────────────────────────────────────────────

    fn local_source() -> Source {
        use crate::model::SourceKind;
        Source {
            id: "lokal".into(),
            name: "Tablet".into(),
            kind: SourceKind::Local {
                saf_uri: "{}".into(),
                display_path: "DCIM".into(),
            },
            enabled: true,
            subfolders: vec![],
            excluded_subfolders: vec![],
            include_root: None,
            include_new_subfolders: None,
            include_videos: None,
            min_width: 0,
            min_height: 0,
            sync_interval_minutes: 60,
            last_sync: None,
        }
    }

    fn test_jpeg(w: u32, h: u32) -> Vec<u8> {
        use image::ImageEncoder;
        let img = image::RgbImage::new(w, h);
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
            .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }
}
