//! Permanenter, rotierender Bild-Cache (FA-26, FA-27).
//!
//! Die Diashow liest ausschließlich aus diesem Cache. Dadurch läuft sie auch
//! bei Netzwerkausfall unterbrechungsfrei weiter (FA-26) und übersteht App- und
//! Geräteneustart (FA-27), weil sowohl die Bilddateien als auch der Index auf
//! dem Gerät liegen.
//!
//! Aufteilung: [`index`] hält die reine, testbare Datenstruktur, dieses Modul
//! das Dateisystem.

pub mod index;

pub use index::{CacheEntry, CacheIndex, DeltaState, MediaKind};

/// Ergebnis einer Medienauslieferung an das Asset-Protokoll (E-88).
#[derive(Debug)]
pub struct MediaPayload {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub total_len: u64,
    /// Bei HTTP-`Range`-Anfragen `(start, end)` inklusiv für `206 Partial Content`.
    pub range: Option<(u64, u64)>,
}

/// Zerlegt einen HTTP-`Range`-Header (`bytes=start-end`, `bytes=start-`, `bytes=-suffix`)
/// in ein inklusives Byte-Intervall `(start, end)` innerhalb `0..total` (E-88).
pub fn parse_byte_range(header: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_s.is_empty() {
        total - 1
    } else {
        end_s.parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

use crate::decode::Prepared;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("Cache-IO fehlgeschlagen: {0}")]
    Io(#[from] std::io::Error),
    #[error("Cache-Index ist beschädigt: {0}")]
    Corrupt(#[from] serde_json::Error),
    #[error("Cache-Limit erreicht")]
    CacheFull,
    #[error("{0}")]
    Invalid(String),
}

impl CacheError {
    /// Ist der Speicher des Geraets voll (E-69)?
    ///
    /// Dann scheitert jede weitere Datei genauso; der Abgleich bricht ab,
    /// statt jedes Bild erst zu dekodieren und dann nicht ablegen zu koennen.
    pub fn is_storage_full(&self) -> bool {
        matches!(self, Self::Io(e) if e.kind() == std::io::ErrorKind::StorageFull)
    }

    /// Ist das konfigurierte Cache-Limit erreicht (E-103)?
    pub fn is_cache_full(&self) -> bool {
        matches!(self, Self::CacheFull)
    }
}

/// Kennzahlen für die Einstellungsoberfläche (Fußzeile des Design-Entwurfs).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub images: usize,
    pub bytes: u64,
    pub max_bytes: u64,
    /// Wie viele Bilder aktuell aus der Diashow ausgeschlossen sind (FA-30).
    pub excluded: usize,
    /// Belegung durch Vorschaubilder (E-25), getrennt ausgewiesen.
    ///
    /// Ohne diese Zahl wäre die Cachegröße in den Einstellungen systematisch zu
    /// klein: bei 5 000 Bildern kommen gut 100 MB Vorschau dazu, die auf dem
    /// Gerät liegen, aber in `bytes` nicht auftauchen.
    pub thumb_bytes: u64,
    /// Bytes, die durch deaktivierte Quellen oder ausgeschlossene Bilder bei
    /// Bedarf freigegeben werden können (E-103).
    pub reclaimable_bytes: u64,
}

pub struct Cache {
    root: PathBuf,
    index: CacheIndex,
    /// Der Index wurde seit dem letzten Schreiben verändert.
    ///
    /// Nötig, weil `mark_shown` bei jedem Bildwechsel läuft — den kompletten
    /// Index dabei jedes Mal zu schreiben, wäre im Dauerbetrieb sinnlose
    /// Schreiblast auf dem Flash-Speicher (R-08).
    dirty: bool,
}

impl Cache {
    /// Öffnet den Cache unter `root` und lädt den Index.
    ///
    /// Ein fehlender oder beschädigter Index ist kein harter Fehler: dann
    /// startet die App mit leerem Index und baut ihn beim nächsten Sync neu auf
    /// (NF-02, Selbstheilung).
    pub fn open(root: impl AsRef<Path>) -> Result<Self, CacheError> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(root.join("images"))?;
        // Vorschaubilder liegen getrennt, damit `drop_entries_without_file`
        // und der Ringpuffer weiterhin nur über die Bilddateien laufen (E-25).
        std::fs::create_dir_all(root.join("thumbs"))?;

        let index_path = root.join("index.json");
        let mut index = match std::fs::read(&index_path) {
            Ok(bytes) => serde_json::from_slice::<CacheIndex>(&bytes).unwrap_or_else(|e| {
                log::warn!("Cache-Index unlesbar, starte mit leerem Index: {e}");
                CacheIndex::new()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => CacheIndex::new(),
            Err(e) => return Err(e.into()),
        };
        index.rebuild_lookup();

        let mut cache = Self {
            root,
            index,
            dirty: false,
        };
        cache.drop_entries_without_file();
        let upgraded = cache.index.invalidate_for_resolution_upgrade();
        if upgraded > 0 {
            cache.dirty = true;
            log::info!(
                "Cache-Auflösung auf E-102 (lange Displaykante) migriert: {upgraded} Fotos für einmaligen Neu-Sync markiert"
            );
            let _ = cache.flush();
        }
        Ok(cache)
    }

    /// Erzeugt einen leeren, nicht an das Dateisystem gebundenen Cache (E-99).
    ///
    /// Wird genutzt, wenn eine gewählte SD-Karte beim Start fehlt: so bleibt
    /// der interne `imagecache/`-Ordner garantiert unangetastet.
    pub fn empty(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
            index: CacheIndex::new(),
            dirty: false,
        }
    }

    /// Wurzelverzeichnis dieses Caches.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Entfernt Indexeinträge, deren Bilddatei fehlt.
    ///
    /// Kann nach einem Absturz mitten im Schreiben auftreten. Ohne diesen
    /// Abgleich lieferte die Diashow tote Verweise und würde stocken (NF-02).
    fn drop_entries_without_file(&mut self) {
        let missing: Vec<String> = self
            .index
            .values()
            .filter(|e| e.cached && !self.media_path(&e.id, e.media_kind).exists())
            .map(|e| e.id.clone())
            .collect();
        if missing.is_empty() {
            return;
        }
        log::warn!("{} Cache-Einträge ohne Datei entfernt", missing.len());
        for id in missing {
            self.index.remove(&id);
        }
        self.dirty = true;
    }

    pub fn index(&self) -> &CacheIndex {
        &self.index
    }

    /// Pfad der Cache-Datei zu einer Id. Ausschließlich hier gebildet, damit
    /// keine vom Frontend gelieferte Id in einen Pfad außerhalb des Caches
    /// zeigen kann.
    pub fn image_path(&self, id: &str) -> PathBuf {
        self.root.join("images").join(format!("{id}.jpg"))
    }

    /// Traegt die Herkunft eines per Mail eingetroffenen Fotos nach (E-30).
    ///
    /// Getrennt von [`Self::store`], weil `store` sonst einen neunten
    /// Parameter braeuchte, den drei von vier Quellenarten nie fuellen.
    pub fn set_mail_meta(&mut self, id: &str, meta: crate::cache::index::MailMeta) -> bool {
        match self.index.get_mut(id) {
            Some(e) => {
                e.mail = Some(meta);
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    /// Gibt ein Foto aus der Quarantaene frei (F4).
    pub fn release_quarantine(&mut self, id: &str) -> bool {
        match self.index.get_mut(id).and_then(|e| e.mail.as_mut()) {
            Some(m) if m.quarantined => {
                m.quarantined = false;
                self.dirty = true;
                true
            }
            _ => false,
        }
    }

    /// Ids der abgelegten Bilddateien (Wartung F10).
    ///
    /// Liest das Verzeichnis, nicht den Index — das ist ja der Sinn der
    /// Pruefung: beide Seiten unabhaengig erheben und vergleichen.
    pub fn image_ids_on_disk(&self) -> Vec<String> {
        ids_in(&self.root.join("images"))
    }

    /// Ids der abgelegten Vorschaubilder (Wartung F10).
    pub fn thumb_ids_on_disk(&self) -> Vec<String> {
        ids_in(&self.root.join("thumbs"))
    }

    /// Groesse einer Bilddatei samt Vorschau, in Bytes (Wartung F9/F10).
    pub fn file_bytes(&self, id: &str) -> u64 {
        let bild = std::fs::metadata(self.image_path(id))
            .map(|m| m.len())
            .unwrap_or(0);
        let vorschau = std::fs::metadata(self.thumb_path(id))
            .map(|m| m.len())
            .unwrap_or(0);
        bild + vorschau
    }

    /// Loescht verwaiste Dateien und Eintraege ohne Datei (Wartung F10).
    ///
    /// Gibt zurueck, wie viele Bytes frei wurden. Die Auswahl trifft
    /// [`crate::maintenance::check_database`]; hier wird nur ausgefuehrt —
    /// damit die Entscheidung, was verwaist ist, ohne Dateisystem pruefbar
    /// bleibt.
    pub fn repair(&mut self, check: &crate::maintenance::DatabaseCheck) -> u64 {
        let mut frei = 0u64;

        for id in &check.orphan_files {
            frei += std::fs::metadata(self.image_path(id))
                .map(|m| m.len())
                .unwrap_or(0);
            let _ = std::fs::remove_file(self.image_path(id));
        }
        for id in &check.orphan_thumbs {
            frei += std::fs::metadata(self.thumb_path(id))
                .map(|m| m.len())
                .unwrap_or(0);
            let _ = std::fs::remove_file(self.thumb_path(id));
        }

        // Eintraege ohne Datei koennen nichts freigeben, muessen aber weg:
        // die Diashow zoege sie sonst und zeigte nichts.
        for id in &check.missing_files {
            if self.index.remove(id).is_some() {
                self.dirty = true;
            }
        }

        frei
    }

    /// Setzt Anzeigezeitpunkt und -zaehler zurueck (Wartung F3).
    ///
    /// Reicht an den Index weiter und merkt sich, dass geschrieben werden
    /// muss — sonst ginge das Zuruecksetzen beim naechsten Neustart verloren.
    pub fn reset_history(&mut self, ids: &[String]) -> usize {
        let n = self.index.reset_history(ids);
        if n > 0 {
            self.dirty = true;
        }
        n
    }

    /// Schickt alle Fotos eines Absenders zurueck in die Quarantaene (F4).
    ///
    /// Gegenstueck zum Entfernen aus der Freigabeliste: wer nicht mehr
    /// vertraut wird, dessen Bilder sollen auf Wunsch wieder warten. Der
    /// Vergleich ignoriert Gross- und Kleinschreibung, wie `is_allowed`.
    ///
    /// Gibt zurueck, wie viele Eintraege sich geaendert haben.
    pub fn quarantine_sender(&mut self, source_id: &str, sender: &str) -> usize {
        let wanted = sender.trim().to_lowercase();
        let mut n = 0;
        for entry in self.index.values_mut() {
            if entry.source_id != source_id {
                continue;
            }
            let Some(m) = entry.mail.as_mut() else {
                continue;
            };
            if m.quarantined || m.sender.trim().to_lowercase() != wanted {
                continue;
            }
            m.quarantined = true;
            n += 1;
        }
        if n > 0 {
            self.dirty = true;
        }
        n
    }

    /// Wie viele Fotos dieses Absenders liegen im Cache? (F4)
    ///
    /// Grundlage der Rueckfrage beim Entfernen — ohne die Zahl waere „Fotos
    /// zurueck in die Quarantaene?" eine Frage ins Blaue.
    pub fn sender_photo_count(&self, source_id: &str, sender: &str) -> usize {
        let wanted = sender.trim().to_lowercase();
        self.index
            .values()
            .filter(|e| e.source_id == source_id)
            .filter(|e| {
                e.mail
                    .as_ref()
                    .is_some_and(|m| m.sender.trim().to_lowercase() == wanted)
            })
            .count()
    }

    /// Pfad des Vorschaubilds zu einer Id (E-25). Wie [`Self::image_path`]
    /// ausschließlich hier gebildet.
    pub fn thumb_path(&self, id: &str) -> PathBuf {
        self.root.join("thumbs").join(format!("{id}.jpg"))
    }

    /// Liefert das Vorschaubild und erzeugt es beim ersten Zugriff (E-25).
    ///
    /// Erzeugt statt beim Synchronisieren: ein Cache mit 5 000 Bildern hätte
    /// sonst einen mehrminütigen Nachziehlauf beim ersten Start nach dem
    /// Update. So entsteht jedes Vorschaubild erst, wenn der Browser die Seite
    /// anfordert, in der es liegt.
    ///
    /// Am Gerät gemessen: das Öffnen des Browsers erzeugt die Vorschau für die
    /// gesamte geladene Seite von 200 Einträgen, nicht nur für die sichtbaren
    /// Zellen — Chromiums `loading="lazy"` greift bei den kurzen Kacheln
    /// grosszügiger, als die Sichtbarkeit vermuten lässt. 200 Stück wogen
    /// 4,2 MB und waren ohne merkliche Verzögerung da.
    ///
    /// Der Rückgabewert ist `None`, wenn die Id unbekannt ist oder das
    /// Cache-Bild fehlt; das Frontend zeigt dann einen Platzhalter statt eines
    /// kaputten Bildes.
    pub fn read_or_make_thumb(&mut self, id: &str) -> Option<Vec<u8>> {
        let entry = self.index.get(id)?;
        if !entry.cached || entry.is_video() {
            return None;
        }

        if let Ok(bytes) = std::fs::read(self.thumb_path(id)) {
            return Some(bytes);
        }

        let full = std::fs::read(self.image_path(id)).ok()?;
        let thumb = match crate::decode::thumbnail(&full, crate::decode::THUMB_EDGE) {
            Ok(t) => t,
            Err(e) => {
                log::warn!("Vorschaubild für {id} nicht erzeugbar: {e}");
                return None;
            }
        };

        if let Err(e) = write_atomic(&self.thumb_path(id), &thumb) {
            // Nicht schreibbar ist kein Grund, nichts zu liefern — dann wird es
            // beim nächsten Mal eben neu berechnet.
            log::warn!("Vorschaubild für {id} nicht schreibbar: {e}");
        } else if let Some(entry) = self.index.get_mut(id) {
            entry.thumb_bytes = Some(thumb.len() as u64);
            self.dirty = true;
        }

        Some(thumb)
    }

    /// Dateipfad einer gecachten Bild- oder Videodatei (E-88).
    pub fn media_path(&self, id: &str, kind: MediaKind) -> PathBuf {
        match kind {
            MediaKind::Image => self.image_path(id),
            MediaKind::Video => self.root.join("images").join(format!("{id}.video")),
        }
    }

    /// Liest eine Cache-Datei (Bild oder Video), bei Videos mit HTTP-`Range`-Unterstützung (E-88).
    ///
    /// Begrenzt offene Range-Anfragen (`bytes=0-`) bei Videos auf höchstens 2 MB
    /// je Stück, damit ein 50-MB-Clip nicht komplett in den RAM gelesen wird (R-03).
    pub fn read_media(&self, id: &str, range_header: Option<&str>) -> Option<MediaPayload> {
        use std::io::{Read, Seek, SeekFrom};

        let entry = self.index.get(id)?;
        if !entry.cached {
            return None;
        }
        let path = self.media_path(id, entry.media_kind);
        let content_type = match entry.media_kind {
            MediaKind::Image => "image/jpeg".to_string(),
            MediaKind::Video => entry
                .mime_type
                .clone()
                .unwrap_or_else(|| "video/mp4".to_string()),
        };

        let mut file = std::fs::File::open(path).ok()?;
        let total_len = file.metadata().ok()?.len();

        if let Some(raw_range) = range_header {
            let (start, mut end) = parse_byte_range(raw_range, total_len)?;
            const MAX_CHUNK: u64 = 2 * 1024 * 1024;
            if entry.is_video() && end - start + 1 > MAX_CHUNK {
                end = start + MAX_CHUNK - 1;
            }
            let len = (end - start + 1) as usize;
            file.seek(SeekFrom::Start(start)).ok()?;
            let mut buf = vec![0u8; len];
            file.read_exact(&mut buf).ok()?;
            return Some(MediaPayload {
                bytes: buf,
                content_type,
                total_len,
                range: Some((start, end)),
            });
        }

        let mut buf = Vec::with_capacity(total_len as usize);
        file.read_to_end(&mut buf).ok()?;
        Some(MediaPayload {
            bytes: buf,
            content_type,
            total_len,
            range: None,
        })
    }

    /// Liest eine Cache-Datei. Wird vom Asset-Protokoll bedient.
    ///
    /// Die Id wird gegen den Index geprüft — damit kann eine manipulierte URL
    /// keine beliebige Datei vom Gerät ausliefern.
    pub fn read_image(&self, id: &str) -> Option<Vec<u8>> {
        let entry = self.index.get(id)?;
        if !entry.cached {
            return None;
        }
        std::fs::read(self.image_path(id)).ok()
    }

    /// Berechnet den Fokuspunkt eines gecachten Fotos lazy nach (E-92).
    ///
    /// Bestandsbilder von vor E-92 erhalten so beim ersten Prefetch/Anzeigen
    /// ohne Netzwerk-Traffic ihren dauerhaften Fokuspunkt im Index. Videos
    /// liefern `None`.
    pub fn ensure_focal(&mut self, id: &str) -> Option<(f32, f32)> {
        let entry = self.index.get(id)?;
        if !entry.cached || entry.is_video() {
            return None;
        }
        if let (Some(x), Some(y)) = (entry.focal_x, entry.focal_y) {
            return Some((x, y));
        }
        let bytes = std::fs::read(self.image_path(id)).ok()?;
        let img = match image::load_from_memory(&bytes) {
            Ok(i) => i,
            Err(e) => {
                log::warn!("Fokuspunkt für {id} nicht berechenbar: {e}");
                return None;
            }
        };
        let fp = crate::focal::compute_focal(&img);
        if let Some(entry) = self.index.get_mut(id) {
            entry.focal_x = Some(fp.x);
            entry.focal_y = Some(fp.y);
            self.dirty = true;
        }
        Some((fp.x, fp.y))
    }

    /// Legt ein unverändertes Video ab und aktualisiert den Index (FA-11, E-88).
    #[allow(clippy::too_many_arguments)]
    pub fn store_video(
        &mut self,
        source_id: &str,
        rel_path: &str,
        file_name: &str,
        bytes: &[u8],
        mime_type: &str,
        etag: Option<String>,
        remote_size: Option<u64>,
        remote_mtime: Option<i64>,
        now: i64,
    ) -> Result<CacheEntry, CacheError> {
        let id = self.index.allocate_id(source_id, rel_path);
        let path = self.media_path(&id, MediaKind::Video);
        write_atomic(&path, bytes)?;

        let last_shown = self.index.get(&id).and_then(|e| e.last_shown);
        let excluded = self.index.get(&id).map(|e| e.excluded).unwrap_or(false);
        let show_count = self.index.get(&id).map(|e| e.show_count).unwrap_or(0);
        let mail = self.index.get(&id).and_then(|e| e.mail.clone());

        let entry = CacheEntry {
            id,
            source_id: source_id.to_string(),
            rel_path: rel_path.to_string(),
            file_name: file_name.to_string(),
            media_kind: MediaKind::Video,
            mime_type: Some(mime_type.to_string()),
            etag,
            remote_size,
            remote_mtime,
            taken_at: remote_mtime,
            latitude: None,
            longitude: None,
            location_city: None,
            location_country: None,
            focal_x: None,
            focal_y: None,
            width: 0,
            height: 0,
            rotation_deg: 0,
            bytes: bytes.len() as u64,
            added_at: now,
            last_shown,
            show_count,
            excluded,
            mail,
            thumb_bytes: None,
            cached: true,
        };
        self.index.insert(entry.clone());
        self.dirty = true;
        Ok(entry)
    }

    /// Legt ein aufbereitetes Bild ab und aktualisiert den Index.
    ///
    /// Ein bereits vorhandener Eintrag desselben Quellpfads wird überschrieben,
    /// nicht dupliziert (siehe [`CacheIndex::allocate_id`]).
    #[allow(clippy::too_many_arguments)]
    pub fn store(
        &mut self,
        source_id: &str,
        rel_path: &str,
        file_name: &str,
        prepared: Prepared,
        etag: Option<String>,
        remote_size: Option<u64>,
        remote_mtime: Option<i64>,
        now: i64,
    ) -> Result<CacheEntry, CacheError> {
        let id = self.index.allocate_id(source_id, rel_path);
        let path = self.image_path(&id);
        write_atomic(&path, &prepared.bytes)?;

        // Anzeigehistorie eines ersetzten Eintrags erhalten, damit ein Update
        // ein Bild nicht künstlich vor der Verdrängung schützt (FA-27).
        let last_shown = self.index.get(&id).and_then(|e| e.last_shown);
        let excluded = self.index.get(&id).map(|e| e.excluded).unwrap_or(false);
        let show_count = self.index.get(&id).map(|e| e.show_count).unwrap_or(0);
        let rotation_deg = self.index.get(&id).map(|e| e.rotation_deg).unwrap_or(0);
        // Herkunft ueberlebt ein Update: dieselbe Mail, dasselbe Foto in
        // neuer Fassung -- Absender und Quarantaenestand bleiben gueltig.
        let mail = self.index.get(&id).and_then(|e| e.mail.clone());

        let geo = prepared
            .latitude
            .zip(prepared.longitude)
            .and_then(|(lat, lon)| crate::geo::lookup(lat, lon));

        let entry = CacheEntry {
            id,
            source_id: source_id.to_string(),
            rel_path: rel_path.to_string(),
            file_name: file_name.to_string(),
            media_kind: MediaKind::Image,
            mime_type: None,
            etag,
            remote_size,
            remote_mtime,
            taken_at: prepared.taken_at,
            latitude: prepared.latitude,
            longitude: prepared.longitude,
            location_city: geo.as_ref().map(|g| g.city.clone()),
            location_country: geo.map(|g| g.country_code),
            focal_x: prepared.focal_x,
            focal_y: prepared.focal_y,
            width: prepared.width,
            height: prepared.height,
            rotation_deg,
            bytes: prepared.bytes.len() as u64,
            added_at: now,
            last_shown,
            show_count,
            excluded,
            mail,
            // Das alte Vorschaubild passt nicht mehr zum neuen Inhalt.
            thumb_bytes: None,
            cached: true,
        };
        self.index.insert(entry.clone());
        self.dirty = true;
        Ok(entry)
    }

    /// Dreht ein gecachtes Foto sofort um 90° im Uhrzeigersinn (E-94).
    ///
    /// Das Cache-JPEG wird physisch gedreht und atomar überschrieben, das alte
    /// Vorschaubild entfernt, `width`/`height` getauscht und ein vorhandener
    /// Smart-Crop-Fokuspunkt mitgedreht. Die Originaldatei an der Quelle
    /// bleibt unberührt.
    pub fn rotate_90(&mut self, id: &str) -> Result<CacheEntry, CacheError> {
        use image::ImageEncoder;

        let entry = self
            .index
            .get(id)
            .ok_or_else(|| CacheError::Invalid(format!("Unbekanntes Bild: {id}")))?;
        if entry.is_video() {
            return Err(CacheError::Invalid(
                "Videos können nicht gedreht werden".into(),
            ));
        }

        let path = self.image_path(id);
        let raw = std::fs::read(&path)?;
        let img = image::load_from_memory(&raw)
            .map_err(|e| CacheError::Invalid(format!("Bild konnte nicht dekodiert werden: {e}")))?;
        let rotated = img.rotate90().to_rgb8();

        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
            .write_image(
                rotated.as_raw(),
                rotated.width(),
                rotated.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| CacheError::Invalid(format!("JPEG-Kodierung fehlgeschlagen: {e}")))?;

        write_atomic(&path, &out)?;
        let _ = std::fs::remove_file(self.thumb_path(id));

        let entry = self
            .index
            .get_mut(id)
            .ok_or_else(|| CacheError::Invalid(format!("Unbekanntes Bild: {id}")))?;
        std::mem::swap(&mut entry.width, &mut entry.height);
        entry.bytes = out.len() as u64;
        entry.thumb_bytes = None;
        entry.rotation_deg = (entry.rotation_deg + 90) % 360;
        if let (Some(fx), Some(fy)) = (entry.focal_x, entry.focal_y) {
            entry.focal_x = Some((1.0 - fy).clamp(0.0, 1.0));
            entry.focal_y = Some(fx.clamp(0.0, 1.0));
        }
        self.dirty = true;
        Ok(entry.clone())
    }

    /// Löscht Bild/Video und Indexeintrag.
    pub fn remove(&mut self, id: &str) {
        if let Some(entry) = self.index.remove(id) {
            let _ = std::fs::remove_file(self.media_path(id, entry.media_kind));
            // Ohne das blieben Vorschaubilder als Waisen liegen — unsichtbar,
            // weil `drop_entries_without_file` nur die Mediendateien prüft.
            let _ = std::fs::remove_file(self.thumb_path(id));
            self.dirty = true;
        }
    }

    /// Setzt Delta-Kriterien für Bilder ohne GPS zurück (E-89).
    pub fn clear_delta_for_missing_geo(&mut self) -> usize {
        let n = self.index.clear_delta_for_missing_geo();
        if n > 0 {
            self.dirty = true;
        }
        n
    }

    /// Entfernt alle Bilder einer Quelle — beim Löschen der Quelle.
    pub fn remove_source(&mut self, source_id: &str) -> usize {
        let ids = self.index.ids_for_source(source_id);
        let n = ids.len();
        for id in ids {
            self.remove(&id);
        }
        n
    }

    /// Entfernt Bilder, die an der Quelle nicht mehr existieren.
    pub fn remove_missing(&mut self, source_id: &str, seen: &HashSet<String>) -> usize {
        let ids = self.index.ids_missing_at_source(source_id, seen);
        let n = ids.len();
        for id in ids {
            self.remove(&id);
        }
        n
    }

    /// Löscht nur die Bild-/Video- und Vorschaudatei, behält aber alle
    /// Metadaten im Index (`cached = false`, `bytes = 0`, E-103).
    pub fn evict_media(&mut self, id: &str) -> u64 {
        let Some(entry) = self.index.get_mut(id) else {
            return 0;
        };
        if !entry.cached {
            return 0;
        }
        let kind = entry.media_kind;
        let freed = entry.bytes;
        entry.cached = false;
        entry.bytes = 0;
        entry.thumb_bytes = None;
        let _ = std::fs::remove_file(self.media_path(id, kind));
        let _ = std::fs::remove_file(self.thumb_path(id));
        self.dirty = true;
        freed
    }

    /// Räumt freigebbare Dateien (ausgeschlossene Bilder und deaktivierte
    /// Quellen) ab, bis `target_bytes` eingehalten ist (E-103).
    ///
    /// Metadaten bleiben im Index erhalten (`cached = false`). Aktive,
    /// nicht-ausgeschlossene Bilder werden niemals angetastet.
    pub fn reclaim_for_limit(
        &mut self,
        target_bytes: u64,
        enabled_sources: &HashSet<String>,
        protected: &HashSet<String>,
    ) -> usize {
        let victims = self
            .index
            .select_reclaimable(target_bytes, enabled_sources, protected);
        let n = victims.len();
        for id in victims {
            self.evict_media(&id);
        }
        if n > 0 {
            log::info!(
                "Warm-Cache: {n} Dateien deaktivierter/ausgeschlossener Einträge freigegeben"
            );
        }
        n
    }

    /// Stellt sicher, dass für `incoming_bytes` (abzüglich einer ggf. ersetzten
    /// Datei) Platz innerhalb von `max_bytes` vorhanden ist (E-103).
    ///
    /// Gibt bei Bedarf zuerst ausgeschlossene Bilder und Dateien deaktivierter
    /// Quellen frei. Reicht das nicht, liefert die Methode [`CacheError::CacheFull`],
    /// ohne aktive Bilder zu verdrängen.
    pub fn ensure_space_for(
        &mut self,
        incoming_bytes: u64,
        replacing_id: Option<&str>,
        max_bytes: u64,
        enabled_sources: &HashSet<String>,
        protected: &HashSet<String>,
    ) -> Result<usize, CacheError> {
        let existing_bytes = replacing_id
            .and_then(|id| self.index.get(id))
            .filter(|e| e.cached)
            .map(|e| e.bytes)
            .unwrap_or(0);
        let needed = incoming_bytes.saturating_sub(existing_bytes);
        if self.index.total_bytes().saturating_add(needed) <= max_bytes {
            return Ok(0);
        }
        let target = max_bytes.saturating_sub(needed);
        let reclaimed = self.reclaim_for_limit(target, enabled_sources, protected);
        if self.index.total_bytes().saturating_add(needed) <= max_bytes {
            Ok(reclaimed)
        } else {
            Err(CacheError::CacheFull)
        }
    }

    /// Setzt den Ringpuffer durch (FA-27). Gibt die Zahl verdrängter Bilder zurück.
    pub fn enforce_limit(&mut self, max_bytes: u64, protected: &HashSet<String>) -> usize {
        let victims = self.index.select_for_eviction(max_bytes, protected);
        let n = victims.len();
        for id in victims {
            self.remove(&id);
        }
        if n > 0 {
            log::info!("Ringpuffer: {n} Bilder verdrängt");
        }
        n
    }

    pub fn mark_shown(&mut self, id: &str, now: i64) {
        if self.index.mark_shown(id, now) {
            self.dirty = true;
        }
    }

    /// FA-30: Bild aus der Diashow nehmen, ohne es an der Quelle zu löschen.
    pub fn set_excluded(&mut self, id: &str, excluded: bool) -> bool {
        let ok = self.index.set_excluded(id, excluded);
        if ok {
            self.dirty = true;
        }
        ok
    }

    pub fn stats(&self, max_bytes: u64) -> CacheStats {
        CacheStats {
            images: self.index.cached_len(),
            bytes: self.index.total_bytes(),
            max_bytes,
            excluded: self
                .index
                .values()
                .filter(|e| e.cached && e.excluded)
                .count(),
            thumb_bytes: self.index.thumb_bytes(),
            reclaimable_bytes: 0,
        }
    }

    pub fn stats_for_sources(
        &self,
        max_bytes: u64,
        enabled_sources: &HashSet<String>,
        protected: &HashSet<String>,
    ) -> CacheStats {
        CacheStats {
            images: self.index.cached_len(),
            bytes: self.index.total_bytes(),
            max_bytes,
            excluded: self
                .index
                .values()
                .filter(|e| e.cached && e.excluded)
                .count(),
            thumb_bytes: self.index.thumb_bytes(),
            reclaimable_bytes: self.index.reclaimable_bytes(enabled_sources, protected),
        }
    }

    /// Schreibt den Index, falls er sich geändert hat.
    /// Wird periodisch, beim Pausieren der App und beim Beenden aufgerufen.
    pub fn flush(&mut self) -> Result<(), CacheError> {
        if !self.dirty {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&self.index)?;
        write_atomic(&self.root.join("index.json"), &bytes)?;
        self.dirty = false;
        Ok(())
    }
}

/// Schreibt über eine temporäre Datei und benennt sie um.
///
/// Ohne das könnte ein Stromausfall mitten im Schreiben (R-08, im Dauerbetrieb
/// realistisch) einen halben Index oder ein halbes Bild hinterlassen.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erkennt_vollen_speicher_e_69() {
        let voll = CacheError::Io(std::io::Error::from(std::io::ErrorKind::StorageFull));
        assert!(voll.is_storage_full());
        let anderes = CacheError::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(!anderes.is_storage_full());
    }

    /// Legt ein temporäres Cache-Verzeichnis an. Bewusst ohne `tempfile`-Crate,
    /// um die Abhängigkeitsliste klein zu halten (NF-10).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("slowshow-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn prepared(size: usize) -> Prepared {
        Prepared {
            bytes: vec![0xAB; size],
            width: 1920,
            height: 1080,
            taken_at: Some(1700),
            latitude: None,
            longitude: None,
            focal_x: None,
            focal_y: None,
        }
    }

    /// Echtes JPEG — `prepared()` liefert Fuellbytes, aus denen sich kein
    /// Vorschaubild dekodieren laesst.
    fn real_prepared(w: u32, h: u32) -> Prepared {
        use image::{ImageEncoder, Rgb, RgbImage};
        let mut img = RgbImage::new(w, h);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = Rgb([(x % 256) as u8, (y % 256) as u8, 64]);
        }
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85)
            .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .unwrap();
        Prepared {
            bytes,
            width: w,
            height: h,
            taken_at: Some(1700),
            latitude: None,
            longitude: None,
            focal_x: None,
            focal_y: None,
        }
    }

    #[test]
    fn vorschaubild_entsteht_beim_ersten_zugriff_e_25() {
        let dir = TempDir::new("thumb-lazy");
        let mut cache = Cache::open(dir.path()).unwrap();
        let entry = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(800, 600),
                None,
                None,
                None,
                100,
            )
            .unwrap();

        // Beim Ablegen entsteht bewusst noch keines: ein Nachziehlauf ueber
        // 5 000 Bilder beim ersten Start nach dem Update waere minutenlang.
        assert!(!cache.thumb_path(&entry.id).exists());
        assert_eq!(cache.index().get(&entry.id).unwrap().thumb_bytes, None);

        let thumb = cache.read_or_make_thumb(&entry.id).expect("Vorschaubild");
        assert!(!thumb.is_empty());
        assert!(cache.thumb_path(&entry.id).exists());
        assert_eq!(
            cache.index().get(&entry.id).unwrap().thumb_bytes,
            Some(thumb.len() as u64),
            "Groesse wird im Index vermerkt, sonst fehlt sie in der Cachegroesse"
        );
    }

    #[test]
    fn vorschaubild_wird_beim_zweiten_zugriff_gelesen_e_25() {
        let dir = TempDir::new("thumb-cached");
        let mut cache = Cache::open(dir.path()).unwrap();
        let entry = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(800, 600),
                None,
                None,
                None,
                100,
            )
            .unwrap();

        let first = cache.read_or_make_thumb(&entry.id).unwrap();
        // Die Bilddatei loeschen: waere der zweite Aufruf eine Neuberechnung,
        // ginge er jetzt schief.
        std::fs::remove_file(cache.image_path(&entry.id)).unwrap();
        let second = cache.read_or_make_thumb(&entry.id).expect("aus der Datei");
        assert_eq!(first, second);
    }

    #[test]
    fn rotate_90_dreht_bild_masse_fokus_und_loescht_thumb_e_94() {
        let dir = TempDir::new("rotate-90");
        let mut cache = Cache::open(dir.path()).unwrap();
        let mut prep = real_prepared(800, 600);
        prep.focal_x = Some(0.2);
        prep.focal_y = Some(0.3);
        let entry = cache
            .store("s1", "a.jpg", "a.jpg", prep, None, None, None, 100)
            .unwrap();
        assert_eq!(entry.rotation_deg, 0);

        // Vorschaubild erzeugen, damit wir dessen Löschung prüfen können.
        assert!(cache.read_or_make_thumb(&entry.id).is_some());
        assert!(cache.thumb_path(&entry.id).exists());

        // 1. Drehung: 0 -> 90, 800x600 -> 600x800, (0.2, 0.3) -> (0.7, 0.2)
        let r1 = cache.rotate_90(&entry.id).unwrap();
        assert_eq!((r1.width, r1.height), (600, 800));
        assert_eq!(r1.rotation_deg, 90);
        assert_eq!(r1.thumb_bytes, None);
        assert!(!cache.thumb_path(&entry.id).exists());
        assert!((r1.focal_x.unwrap() - 0.7).abs() < 1e-5);
        assert!((r1.focal_y.unwrap() - 0.2).abs() < 1e-5);

        // Physisches JPEG hat ebenfalls die getauschten Maße.
        let decoded = image::load_from_memory(&cache.read_image(&entry.id).unwrap()).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (600, 800));

        // 2., 3., 4. Drehung -> voller Zyklus zurück auf 0° und Ausgangsmaße.
        let r2 = cache.rotate_90(&entry.id).unwrap();
        assert_eq!(r2.rotation_deg, 180);
        assert_eq!((r2.width, r2.height), (800, 600));

        let r3 = cache.rotate_90(&entry.id).unwrap();
        assert_eq!(r3.rotation_deg, 270);
        assert_eq!((r3.width, r3.height), (600, 800));

        let r4 = cache.rotate_90(&entry.id).unwrap();
        assert_eq!(r4.rotation_deg, 0);
        assert_eq!((r4.width, r4.height), (800, 600));
        assert!((r4.focal_x.unwrap() - 0.2).abs() < 1e-5);
        assert!((r4.focal_y.unwrap() - 0.3).abs() < 1e-5);

        // Re-Sync (store) übernimmt bestehendes rotation_deg.
        let r_once = cache.rotate_90(&entry.id).unwrap();
        assert_eq!(r_once.rotation_deg, 90);
        let updated = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(800, 600),
                None,
                None,
                None,
                200,
            )
            .unwrap();
        assert_eq!(updated.rotation_deg, 90);

        // Videos lehnen rotate_90 ab.
        let vid = cache
            .store_video(
                "s1",
                "v.mp4",
                "v.mp4",
                b"fake",
                "video/mp4",
                None,
                None,
                None,
                300,
            )
            .unwrap();
        assert!(cache.rotate_90(&vid.id).is_err());
    }

    #[test]
    fn remove_raeumt_das_vorschaubild_mit_weg_e_25() {
        let dir = TempDir::new("thumb-remove");
        let mut cache = Cache::open(dir.path()).unwrap();
        let entry = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(400, 300),
                None,
                None,
                None,
                100,
            )
            .unwrap();
        cache.read_or_make_thumb(&entry.id).unwrap();
        let thumb = cache.thumb_path(&entry.id);
        assert!(thumb.exists());

        cache.remove(&entry.id);
        assert!(
            !thumb.exists(),
            "sonst bleiben Waisen liegen -- drop_entries_without_file prueft nur Bilddateien"
        );
    }

    #[test]
    fn vorschaubild_zaehlt_in_die_cachegroesse_e_25() {
        let dir = TempDir::new("thumb-stats");
        let mut cache = Cache::open(dir.path()).unwrap();
        let entry = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(800, 600),
                None,
                None,
                None,
                100,
            )
            .unwrap();

        assert_eq!(cache.stats(1000).thumb_bytes, 0);
        let thumb = cache.read_or_make_thumb(&entry.id).unwrap();
        assert_eq!(cache.stats(1000).thumb_bytes, thumb.len() as u64);
    }

    #[test]
    fn ensure_focal_berechnet_und_speichert_lazy_e_92() {
        let dir = TempDir::new("focal-lazy");
        let mut cache = Cache::open(dir.path()).unwrap();
        let entry = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(320, 240),
                None,
                None,
                None,
                100,
            )
            .unwrap();
        assert_eq!(entry.focal_x, None);
        assert_eq!(entry.focal_y, None);

        let (x, y) = cache.ensure_focal(&entry.id).expect("Fokuspunkt");
        assert!(x.is_finite() && (0.0..=1.0).contains(&x));
        assert!(y.is_finite() && (0.0..=1.0).contains(&y));
        assert_eq!(cache.index().get(&entry.id).unwrap().focal_x, Some(x));
        assert_eq!(cache.index().get(&entry.id).unwrap().focal_y, Some(y));

        // Zweiter Aufruf liest direkt aus dem Index ohne Datei.
        std::fs::remove_file(cache.image_path(&entry.id)).unwrap();
        assert_eq!(cache.ensure_focal(&entry.id), Some((x, y)));

        // Videos erhalten keinen Fokuspunkt.
        let vid = cache
            .store_video(
                "s1",
                "clip.mp4",
                "clip.mp4",
                &[0u8; 32],
                "video/mp4",
                None,
                None,
                None,
                100,
            )
            .unwrap();
        assert_eq!(cache.ensure_focal(&vid.id), None);
    }

    #[test]
    fn unbekannte_id_liefert_kein_vorschaubild() {
        // Das Asset-Protokoll reicht Ids aus der WebView durch. Ohne die
        // Indexpruefung koennte eine manipulierte URL Dateien ausserhalb des
        // Caches erreichen.
        let dir = TempDir::new("thumb-unknown");
        let mut cache = Cache::open(dir.path()).unwrap();
        assert_eq!(cache.read_or_make_thumb("../../etc/passwd"), None);
        assert_eq!(cache.read_or_make_thumb("gibtsnicht"), None);
    }

    #[test]
    fn store_verwirft_das_alte_vorschaubild_e_25() {
        // Nach einem Update an der Quelle passt die alte Vorschau nicht mehr.
        let dir = TempDir::new("thumb-replace");
        let mut cache = Cache::open(dir.path()).unwrap();
        let entry = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(800, 600),
                None,
                None,
                None,
                100,
            )
            .unwrap();
        cache.read_or_make_thumb(&entry.id).unwrap();
        assert!(cache.index().get(&entry.id).unwrap().thumb_bytes.is_some());

        let again = cache
            .store(
                "s1",
                "a.jpg",
                "a.jpg",
                real_prepared(400, 300),
                None,
                None,
                None,
                200,
            )
            .unwrap();
        assert_eq!(again.thumb_bytes, None);
    }

    #[test]
    fn store_legt_datei_und_indexeintrag_an() {
        let dir = TempDir::new("store");
        let mut cache = Cache::open(dir.path()).unwrap();

        let entry = cache
            .store(
                "s1",
                "a/1.jpg",
                "1.jpg",
                prepared(500),
                Some("tag".into()),
                Some(9),
                Some(7),
                100,
            )
            .unwrap();

        assert_eq!(entry.bytes, 500);
        assert_eq!(entry.taken_at, Some(1700));
        assert!(cache.image_path(&entry.id).exists());
        assert_eq!(cache.read_image(&entry.id).unwrap().len(), 500);
        assert_eq!(cache.index().total_bytes(), 500);
    }

    #[test]
    fn store_ueberschreibt_statt_zu_duplizieren() {
        let dir = TempDir::new("overwrite");
        let mut cache = Cache::open(dir.path()).unwrap();

        let a = cache
            .store("s1", "1.jpg", "1.jpg", prepared(500), None, None, None, 100)
            .unwrap();
        let b = cache
            .store("s1", "1.jpg", "1.jpg", prepared(300), None, None, None, 200)
            .unwrap();

        assert_eq!(a.id, b.id, "derselbe Quellpfad behält seine Cache-Datei");
        assert_eq!(cache.index().len(), 1);
        assert_eq!(cache.index().total_bytes(), 300, "Größe wurde aktualisiert");
    }

    #[test]
    fn store_erhaelt_anzeigehistorie_ueber_updates() {
        let dir = TempDir::new("history");
        let mut cache = Cache::open(dir.path()).unwrap();
        let a = cache
            .store("s1", "1.jpg", "1.jpg", prepared(100), None, None, None, 10)
            .unwrap();
        cache.mark_shown(&a.id, 555);
        cache.set_excluded(&a.id, true);

        let b = cache
            .store("s1", "1.jpg", "1.jpg", prepared(100), None, None, None, 20)
            .unwrap();
        assert_eq!(
            b.last_shown,
            Some(555),
            "sonst entkäme das Bild der Verdrängung"
        );
        assert!(b.excluded, "der Ausschluss aus FA-30 überlebt ein Update");
    }

    #[test]
    fn read_image_lehnt_unbekannte_id_ab() {
        let dir = TempDir::new("guard");
        let cache = Cache::open(dir.path()).unwrap();
        // Schutz gegen manipulierte Asset-URLs.
        assert!(cache.read_image("../../etc/passwd").is_none());
        assert!(cache.read_image("gibtsnicht").is_none());
    }

    #[test]
    fn remove_loescht_datei_und_eintrag() {
        let dir = TempDir::new("remove");
        let mut cache = Cache::open(dir.path()).unwrap();
        let e = cache
            .store("s1", "1.jpg", "1.jpg", prepared(100), None, None, None, 0)
            .unwrap();
        let path = cache.image_path(&e.id);

        cache.remove(&e.id);
        assert!(!path.exists());
        assert_eq!(cache.index().len(), 0);
    }

    #[test]
    fn remove_source_raeumt_nur_die_eigene_quelle() {
        let dir = TempDir::new("removesrc");
        let mut cache = Cache::open(dir.path()).unwrap();
        cache
            .store("s1", "1.jpg", "1.jpg", prepared(100), None, None, None, 0)
            .unwrap();
        cache
            .store("s1", "2.jpg", "2.jpg", prepared(100), None, None, None, 0)
            .unwrap();
        cache
            .store("s2", "3.jpg", "3.jpg", prepared(100), None, None, None, 0)
            .unwrap();

        assert_eq!(cache.remove_source("s1"), 2);
        assert_eq!(cache.index().len(), 1);
        assert_eq!(cache.index().count_for_source("s2"), 1);
    }

    #[test]
    fn enforce_limit_setzt_ringpuffer_durch_fa_27() {
        let dir = TempDir::new("ring");
        let mut cache = Cache::open(dir.path()).unwrap();
        for i in 0..5 {
            let e = cache
                .store(
                    "s1",
                    &format!("{i}.jpg"),
                    "x.jpg",
                    prepared(100),
                    None,
                    None,
                    None,
                    0,
                )
                .unwrap();
            cache.mark_shown(&e.id, i as i64);
        }
        assert_eq!(cache.index().total_bytes(), 500);

        let evicted = cache.enforce_limit(250, &HashSet::new());
        assert_eq!(evicted, 3);
        assert!(cache.index().total_bytes() <= 250);
        assert_eq!(cache.index().len(), 2);
    }

    #[test]
    fn cache_ueberlebt_neustart_fa_27() {
        let dir = TempDir::new("persist");
        let id = {
            let mut cache = Cache::open(dir.path()).unwrap();
            let e = cache
                .store(
                    "s1",
                    "1.jpg",
                    "1.jpg",
                    prepared(400),
                    Some("t".into()),
                    None,
                    None,
                    42,
                )
                .unwrap();
            cache.mark_shown(&e.id, 99);
            cache.flush().unwrap();
            e.id
        };

        // Zweiter Start — simuliert Geräteneustart.
        let cache = Cache::open(dir.path()).unwrap();
        let e = cache
            .index()
            .get(&id)
            .expect("Eintrag muss den Neustart überleben");
        assert_eq!(e.bytes, 400);
        assert_eq!(e.last_shown, Some(99));
        assert_eq!(e.etag.as_deref(), Some("t"));
        assert!(cache.read_image(&id).is_some());
        // Der Sekundärindex muss nach dem Laden wieder stehen.
        assert!(cache.index().by_source_path("s1", "1.jpg").is_some());
    }

    #[test]
    fn open_verwirft_eintraege_ohne_datei_nf_02() {
        let dir = TempDir::new("selfheal");
        let id = {
            let mut cache = Cache::open(dir.path()).unwrap();
            let e = cache
                .store("s1", "1.jpg", "1.jpg", prepared(100), None, None, None, 0)
                .unwrap();
            cache.flush().unwrap();
            e.id
        };
        // Absturz mitten im Schreiben simulieren: Datei weg, Index noch da.
        std::fs::remove_file(dir.path().join("images").join(format!("{id}.jpg"))).unwrap();

        let cache = Cache::open(dir.path()).unwrap();
        assert_eq!(cache.index().len(), 0, "toter Verweis muss verschwinden");
    }

    #[test]
    fn open_toleriert_kaputten_index_nf_02() {
        let dir = TempDir::new("corrupt");
        std::fs::create_dir_all(dir.path().join("images")).unwrap();
        std::fs::write(dir.path().join("index.json"), b"{ das ist kein json").unwrap();

        let cache = Cache::open(dir.path()).expect("darf nicht scheitern");
        assert_eq!(cache.index().len(), 0);
    }

    #[test]
    fn flush_schreibt_nur_bei_aenderung() {
        let dir = TempDir::new("dirty");
        let mut cache = Cache::open(dir.path()).unwrap();
        let index_path = dir.path().join("index.json");

        cache.flush().unwrap();
        assert!(!index_path.exists(), "ohne Änderung wird nicht geschrieben");

        cache
            .store("s1", "1.jpg", "1.jpg", prepared(10), None, None, None, 0)
            .unwrap();
        cache.flush().unwrap();
        assert!(index_path.exists());
    }

    #[test]
    fn stats_meldet_kennzahlen_fuer_die_oberflaeche() {
        let dir = TempDir::new("stats");
        let mut cache = Cache::open(dir.path()).unwrap();
        let a = cache
            .store("s1", "1.jpg", "1.jpg", prepared(100), None, None, None, 0)
            .unwrap();
        cache
            .store("s1", "2.jpg", "2.jpg", prepared(200), None, None, None, 0)
            .unwrap();
        cache.set_excluded(&a.id, true);

        let s = cache.stats(1000);
        assert_eq!(s.images, 2);
        assert_eq!(s.bytes, 300);
        assert_eq!(s.max_bytes, 1000);
        assert_eq!(s.excluded, 1);
    }
}

#[cfg(test)]
mod sender_tests {
    use super::*;
    use crate::cache::index::MailMeta;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("slowshow-abs-{name}-{}", std::process::id()));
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

    /// Legt ein Foto an und haengt Absenderangaben daran.
    fn mail_photo(cache: &mut Cache, source: &str, name: &str, sender: &str, quarantined: bool) {
        let entry = cache
            .store(
                source,
                name,
                name,
                Prepared {
                    bytes: vec![0xAB; 32],
                    width: 100,
                    height: 100,
                    taken_at: Some(1700),
                    latitude: None,
                    longitude: None,
                    focal_x: None,
                    focal_y: None,
                },
                None,
                None,
                None,
                1700,
            )
            .unwrap();
        cache.set_mail_meta(
            &entry.id,
            MailMeta {
                sender: sender.into(),
                subject: "Testbetreff".into(),
                message_id: name.into(),
                quarantined,
            },
        );
    }

    fn befuellt(dir: &TempDir) -> Cache {
        let mut cache = Cache::open(&dir.0).unwrap();
        mail_photo(&mut cache, "post", "a.jpg", "Oma@Example.ORG", false);
        mail_photo(&mut cache, "post", "b.jpg", "oma@example.org", false);
        mail_photo(&mut cache, "post", "c.jpg", "opa@example.org", false);
        // Gleiche Adresse, andere Quelle: darf nicht mitgenommen werden.
        mail_photo(&mut cache, "zweitpost", "d.jpg", "oma@example.org", false);
        cache
    }

    #[test]
    fn zaehlt_die_fotos_eines_absenders_je_quelle() {
        let dir = TempDir::new("zaehlen");
        let cache = befuellt(&dir);

        // Gross- und Kleinschreibung darf nicht trennen -- sonst zeigte die
        // Rueckfrage beim Entfernen eine zu kleine Zahl an.
        assert_eq!(cache.sender_photo_count("post", "oma@example.org"), 2);
        assert_eq!(cache.sender_photo_count("post", "OMA@EXAMPLE.ORG"), 2);
        assert_eq!(cache.sender_photo_count("post", "opa@example.org"), 1);
        assert_eq!(cache.sender_photo_count("post", "fremd@example.org"), 0);
        assert_eq!(
            cache.sender_photo_count("zweitpost", "oma@example.org"),
            1,
            "Quellen werden getrennt gezaehlt"
        );
    }

    #[test]
    fn schickt_nur_die_fotos_des_absenders_zurueck() {
        let dir = TempDir::new("zurueck");
        let mut cache = befuellt(&dir);

        let n = cache.quarantine_sender("post", "OMA@Example.org");
        assert_eq!(n, 2, "beide Fotos der Oma aus dieser Quelle");

        let quarantaene: Vec<&str> = cache
            .index()
            .values()
            .filter(|e| e.is_quarantined())
            .map(|e| e.file_name.as_str())
            .collect();
        assert_eq!(quarantaene.len(), 2);
        assert!(quarantaene.contains(&"a.jpg") && quarantaene.contains(&"b.jpg"));

        // Der Opa und die zweite Quelle bleiben unberuehrt. Ohne diese Probe
        // faende ein zu weit gefasster Filter niemanden auf.
        assert_eq!(cache.sender_photo_count("post", "opa@example.org"), 1);
        assert!(cache
            .index()
            .values()
            .filter(|e| e.source_id == "zweitpost")
            .all(|e| !e.is_quarantined()));
    }

    #[test]
    fn zaehlt_bereits_wartende_nicht_noch_einmal() {
        // Zweimal hintereinander entfernen darf beim zweiten Mal 0 melden --
        // sonst behauptete die Oberflaeche, sie haette wieder etwas bewegt.
        let dir = TempDir::new("doppelt");
        let mut cache = befuellt(&dir);

        assert_eq!(cache.quarantine_sender("post", "oma@example.org"), 2);
        assert_eq!(cache.quarantine_sender("post", "oma@example.org"), 0);
    }

    #[test]
    fn unbekannter_absender_aendert_nichts() {
        let dir = TempDir::new("unbekannt");
        let mut cache = befuellt(&dir);

        assert_eq!(cache.quarantine_sender("post", "niemand@example.org"), 0);
        assert!(cache.index().values().all(|e| !e.is_quarantined()));
    }

    #[test]
    fn parse_byte_range_verarbeitet_gaengige_http_ranges_e_88() {
        assert_eq!(parse_byte_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_byte_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_byte_range("bytes=50-999", 100), Some((50, 99)));
        assert_eq!(parse_byte_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_byte_range("bytes=100-", 100), None);
        assert_eq!(parse_byte_range("bytes=20-10", 100), None);
        assert_eq!(parse_byte_range("bytes=0-1,2-3", 100), None);
        assert_eq!(parse_byte_range("bytes=0-", 0), None);
    }

    #[test]
    fn video_wird_gespeichert_per_range_gelesen_und_aufgeraeumt_e_88() {
        let dir = TempDir::new("video_range");
        let mut cache = Cache::open(&dir.0).unwrap();
        let payload: Vec<u8> = (0u8..=99).collect();
        let entry = cache
            .store_video(
                "s1",
                "Urlaub/clip.mp4",
                "clip.mp4",
                &payload,
                "video/mp4",
                Some("etag1".into()),
                Some(100),
                Some(1_700_000_000),
                1_700_000_100,
            )
            .unwrap();
        assert!(entry.is_video());
        assert_eq!(entry.mime_type.as_deref(), Some("video/mp4"));

        let partial = cache.read_media(&entry.id, Some("bytes=10-19")).unwrap();
        assert_eq!(partial.content_type, "video/mp4");
        assert_eq!(partial.total_len, 100);
        assert_eq!(partial.range, Some((10, 19)));
        assert_eq!(partial.bytes, (10u8..=19).collect::<Vec<_>>());

        assert!(cache.read_or_make_thumb(&entry.id).is_none());

        cache.remove(&entry.id);
        assert!(!cache.media_path(&entry.id, MediaKind::Video).exists());
    }

    #[test]
    fn warm_cache_raeumt_nur_deaktivierte_und_ausgeschlossene_und_behaelt_metadaten_e_103() {
        let dir = TempDir::new("warm-cache-e103");
        let mut cache = Cache::open(&dir.0).unwrap();
        let prep = |size: usize| Prepared {
            bytes: vec![1u8; size],
            width: 1920,
            height: 1080,
            taken_at: None,
            latitude: None,
            longitude: None,
            focal_x: None,
            focal_y: None,
        };

        let active = cache
            .store("s_on", "a.jpg", "a.jpg", prep(100), None, None, None, 10)
            .unwrap();
        let disabled = cache
            .store("s_off", "b.jpg", "b.jpg", prep(100), None, None, None, 20)
            .unwrap();
        let excl = cache
            .store("s_on", "c.jpg", "c.jpg", prep(100), None, None, None, 30)
            .unwrap();
        cache.mark_shown(&disabled.id, 999);
        cache.set_excluded(&excl.id, true);

        let enabled: HashSet<String> = ["s_on".to_string()].into_iter().collect();
        let protected = HashSet::new();

        // Limit 200: 300 -> muss 100 freigeben; ausgeschlossenes Bild fliegt zuerst.
        let freed = cache.reclaim_for_limit(200, &enabled, &protected);
        assert_eq!(freed, 1);
        assert!(!cache.index().get(&excl.id).unwrap().cached);
        assert!(cache.index().get(&excl.id).unwrap().excluded);
        assert!(!cache.image_path(&excl.id).exists());
        assert_eq!(
            cache.index().delta_state("s_on", "c.jpg", None, None, None),
            DeltaState::Unchanged,
            "geraeumtes ausgeschlossenes Bild darf nicht erneut geladen werden"
        );

        // Jetzt 100 Bytes neues Bild bei Limit 200: deaktivierte Quelle muss weichen.
        let reclaimed = cache
            .ensure_space_for(100, None, 200, &enabled, &protected)
            .unwrap();
        assert_eq!(reclaimed, 1);
        let d_meta = cache.index().get(&disabled.id).unwrap();
        assert!(!d_meta.cached);
        assert_eq!(d_meta.bytes, 0);
        assert_eq!(d_meta.last_shown, Some(999));
        assert_eq!(d_meta.show_count, 1);
        assert!(!cache.image_path(&disabled.id).exists());
        assert_eq!(
            cache
                .index()
                .delta_state("s_off", "b.jpg", None, None, None),
            DeltaState::New,
            "wiederaktivierte Quelle muss fehlende Datei nachladen"
        );

        // Neustart: Metadaten-only-Eintraege duerfen von drop_entries_without_file
        // nicht geloescht werden.
        cache.flush().unwrap();
        let mut reopened = Cache::open(&dir.0).unwrap();
        assert!(reopened.index().get(&disabled.id).is_some());
        assert!(!reopened.index().get(&disabled.id).unwrap().cached);
        assert_eq!(reopened.index().cached_len(), 1);
        assert!(reopened.read_image(&disabled.id).is_none());
        assert!(reopened.read_image(&active.id).is_some());

        // Limit 150, nur noch 1 aktives Bild (100 Bytes) da -> +100 Bytes scheitert
        // mit CacheFull, ohne das aktive Bild zu loeschen.
        let err = reopened
            .ensure_space_for(100, None, 150, &enabled, &protected)
            .unwrap_err();
        assert!(err.is_cache_full());
        assert!(reopened.index().get(&active.id).unwrap().cached);
    }
}

/// Dateinamen eines Verzeichnisses ohne Endung — die Cache-Ids (Wartung F10).
///
/// Ein nicht lesbares Verzeichnis liefert eine leere Liste: die Pruefung
/// meldete dann „nichts verwaist" statt abzubrechen. Das ist die harmlosere
/// Auskunft — sie fuehrt zu keiner Loeschung.
fn ids_in(dir: &Path) -> Vec<String> {
    let Ok(eintraege) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    eintraege
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let pfad = e.path();
            if !matches!(
                pfad.extension().and_then(|x| x.to_str()),
                Some("jpg" | "video")
            ) {
                return None;
            }
            pfad.file_stem()
                .and_then(|x| x.to_str())
                .map(|x| x.to_string())
        })
        .collect()
}
