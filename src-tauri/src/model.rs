//! Datenmodell: Konfiguration und Quellen.
//!
//! Alle Typen werden 1:1 an das Frontend gereicht (`camelCase`) und in
//! `config.json` persistiert (FA-42). Neue Felder brauchen ein `#[serde(default)]`,
//! damit ältere Konfigurationsdateien nach einem Update weiterhin laden (NF-10).

use serde::{Deserialize, Serialize};

// ── Diashow ──────────────────────────────────────────────────────────────────

/// Reihenfolge der Diashow (FA-03, fortgeschrieben durch E-29).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PlayOrder {
    /// Gewichtete Ziehung aus einer Urne (E-29). Siehe `scheduler.rs`.
    #[default]
    Smart,
    /// Zufällig, jedes Bild einmal je Durchlauf.
    ///
    /// Umgesetzt als Sortierung nach einem seed-abhängigen Hash statt als
    /// Urne: das leistet dieselben Garantien — kein Bild zweimal, jedes einmal
    /// je Durchlauf — und bleibt zusätzlich stabil, wenn während des Laufs
    /// Bilder dazukommen.
    Random,
    /// Alphabetisch nach Dateiname.
    ///
    /// Bleibt entgegen dem Erweiterungspapier erhalten (E-29): bei
    /// durchnummerierten Scans ist das der einzige Weg zur richtigen Folge.
    FileName,
    /// Nach Aufnahmedatum, Richtung über [`PlaybackConfig::newest_first`].
    ///
    /// Die Aliase heben alte Konfigurationen an: `takenAt` ist dasselbe, und
    /// `modified` ist entfallen, weil es sich in der Praxis kaum davon
    /// unterschied. Ohne sie schlüge das Laden fehl und der Nutzer verlöre
    /// beim Update alle Einstellungen (NF-10).
    #[serde(alias = "takenAt", alias = "modified")]
    Chronological,
}

/// Zeitraum der Diashow-Auswahl (Erweiterungspapier F5).
///
/// Ein Typ statt Schnellauswahl *und* Jahresliste nebeneinander: beides sind
/// Zeitangaben, und zwei Felder liessen den Zustand „letzte 12 Monate *und*
/// nur 1987" zu, den niemand erklären kann.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", tag = "type", content = "years")]
pub enum TimeFilter {
    #[default]
    All,
    /// Rollendes Fenster ab jetzt.
    Last12Months,
    /// Das laufende Kalenderjahr.
    ThisYear,
    /// Ausdrücklich gewählte Jahre (Mehrfachauswahl).
    Years(Vec<i32>),
}

/// Welche Bilder überhaupt in die Diashow kommen (F5).
///
/// Wirkt vor der Reihenfolge: erst wird ausgewählt, dann gemischt oder
/// sortiert. Deshalb sitzt der Filter in `build_order` und nicht im Planer —
/// sonst müsste jeder Modus ihn erneut anwenden.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackFilter {
    #[serde(default)]
    pub time: TimeFilter,
    /// Nur diese Absender. Leer = alle (auch Bilder ohne Absender).
    #[serde(default)]
    pub senders: Vec<String>,
    /// Bilder ohne Aufnahmedatum mitzeigen.
    ///
    /// Getrennt schaltbar, weil sie sonst bei jeder Jahresauswahl still
    /// verschwänden — bei gescannten Altfotos ohne Betreffjahr wäre das der
    /// halbe Bestand.
    #[serde(default = "default_true")]
    pub include_undated: bool,
}

/// Von Hand statt abgeleitet.
///
/// `#[serde(default = "default_true")]` gilt nur beim Deserialisieren. Ein
/// abgeleitetes `Default` setzte `include_undated` auf `false` — und damit
/// verschwänden bei einer frischen Konfiguration alle Bilder ohne
/// Aufnahmedatum aus der Diashow. Genau das haben die Playlist-Tests gemeldet.
impl Default for PlaybackFilter {
    fn default() -> Self {
        Self {
            time: TimeFilter::default(),
            senders: Vec::new(),
            include_undated: true,
        }
    }
}

/// Feineinstellungen der Wiedergabe (E-29).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackConfig {
    /// Neue Bilder in den ersten 48 Stunden bevorzugen.
    pub new_boost: bool,
    /// Lange nicht Gezeigte bevorzugen.
    pub least_recently_shown: bool,
    /// Serienaufnahmen nicht direkt hintereinander zeigen.
    pub cluster_filter: bool,
    /// Nur für [`PlayOrder::Chronological`]: neueste zuerst statt älteste.
    pub newest_first: bool,
}

impl Default for PlaybackConfig {
    fn default() -> Self {
        Self {
            new_boost: true,
            least_recently_shown: true,
            cluster_filter: true,
            newest_first: false,
        }
    }
}

/// Darstellung bei abweichendem Seitenverhältnis (FA-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FitMode {
    /// Einpassen mit Hintergrund — das ganze Bild bleibt sichtbar.
    #[default]
    Contain,
    /// Formatfüllend mit Beschnitt.
    Cover,
}

/// Umgang mit Hochkantbildern und Extremformaten bei „Ausfüllen“ (E-93).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PortraitMode {
    /// Zwei Hochkantbilder nebeneinander (FA-08); übrige Einzelbilder mit weichgezeichnetem Hintergrund.
    Pair,
    /// Unbeschnitten über weichgezeichnetem, abgedunkeltem Hintergrund.
    #[default]
    Blur,
    /// Randlos ausfüllen (mit Beschnitt).
    Fill,
}

/// Ausrichtung des Rahmens (E-26).
///
/// Als Einstellung und nicht über den Lagesensor: ein fest an die Wand
/// geschraubter Rahmen wird einmal ausgerichtet und soll danach nie wieder
/// drehen — auch nicht, wenn jemand ihn beim Putzen anstößt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Orientation {
    /// Querformat, wie im Design-Canvas (E-13).
    #[default]
    Landscape,
    /// Hochkant montiert.
    Portrait,
    /// Dem Lagesensor folgen.
    Auto,
}

/// Darstellung der Uhr (E-20).
///
/// Gilt getrennt für die Einblendung über dem Foto (FA-07) und für den
/// Nachtmodus (FA-54) — nachts darf eine andere Uhr stehen als tagsüber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ClockStyle {
    /// Ziffern wie im Entwurf (Artboards „Diashow" und „Nachtmodus").
    #[default]
    Digital,
    /// Zeiger auf einem Zifferblatt mit Strichindex.
    Analog,
}

/// Weiche Überblendungen (FA-06).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionConfig {
    pub enabled: bool,
    /// Dauer in Millisekunden.
    pub duration_ms: u32,
}

impl Default for TransitionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            duration_ms: 1200,
        }
    }
}

/// Einblendbare Zusatzinformationen, einzeln schaltbar (FA-07).
/// Sichtbarkeit einer Einblendung in der Diashow (FA-07, E-87).
///
/// Beim Einlesen werden zusätzlich alte Booleans (`true` = `On`, `false` = `Off`)
/// akzeptiert, damit bestehende `config.json`-Dateien und Sicherungen ohne
/// Umbruch laden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayVisibility {
    #[default]
    Off,
    OnTap,
    On,
}

impl<'de> serde::Deserialize<'de> for OverlayVisibility {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = OverlayVisibility;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a boolean or one of \"off\", \"onTap\", \"on\"")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(if v {
                    OverlayVisibility::On
                } else {
                    OverlayVisibility::Off
                })
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                match v {
                    "off" => Ok(OverlayVisibility::Off),
                    "onTap" => Ok(OverlayVisibility::OnTap),
                    "on" => Ok(OverlayVisibility::On),
                    other => Err(E::unknown_variant(other, &["off", "onTap", "on"])),
                }
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

fn default_overlay_on() -> OverlayVisibility {
    OverlayVisibility::On
}

fn default_overlay_on_tap() -> OverlayVisibility {
    OverlayVisibility::OnTap
}

/// Einrastzone für Overlay-Gruppen auf der Diashow (E-90).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum OverlayZone {
    TopLeft,
    TopCenter,
    TopRight,
    #[default]
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl OverlayZone {
    pub fn is_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopCenter | Self::TopRight)
    }
}

/// Größenstufe für Overlay-Gruppen (E-90: 80 % / 100 % / 130 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum OverlayScale {
    Small,
    #[default]
    Medium,
    Large,
}

/// Zeitfenster für den Moment-Streifen rund um das aktuelle Foto (E-91).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MomentWindow {
    Min15,
    #[default]
    Hour1,
    Hour6,
    SameDay,
}

impl MomentWindow {
    /// Halbes Zeitfenster in Sekunden (`None` bei `SameDay`).
    pub fn half_window_secs(self) -> Option<i64> {
        match self {
            Self::Min15 => Some(15 * 60),
            Self::Hour1 => Some(60 * 60),
            Self::Hour6 => Some(6 * 60 * 60),
            Self::SameDay => None,
        }
    }
}

fn default_clock_zone() -> OverlayZone {
    OverlayZone::BottomLeft
}

fn default_caption_zone() -> OverlayZone {
    OverlayZone::BottomRight
}

fn default_moment_limit() -> u32 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayConfig {
    #[serde(default = "default_overlay_on")]
    pub show_clock: OverlayVisibility,
    #[serde(default = "default_overlay_on")]
    pub show_date: OverlayVisibility,
    #[serde(default)]
    pub show_file_name: OverlayVisibility,
    #[serde(default)]
    pub show_taken_at: OverlayVisibility,
    /// Direkter Elternordner des Fotos, bei Root-Fotos Fallback auf Quellenname (E-87).
    #[serde(default)]
    pub show_folder_name: OverlayVisibility,
    /// Aufnahmeort aus EXIF-GPS per Offline-Geocoding (E-89).
    #[serde(default)]
    pub show_location: OverlayVisibility,
    /// Einbrennschutz: Overlays verschieben sich periodisch (NF-07).
    pub pixel_shift: bool,
    /// Zahnrad oben rechts — kurzer Weg in die Einstellungen (FA-40).
    #[serde(default = "default_overlay_on")]
    pub show_settings_button: OverlayVisibility,
    /// Durchgestrichenes Auge — Bild aus der Diashow nehmen (FA-30).
    #[serde(default = "default_overlay_on")]
    pub show_exclude_button: OverlayVisibility,
    /// Drehen-Knopf — Foto um 90° im Uhrzeigersinn drehen (E-94).
    #[serde(default = "default_overlay_on_tap")]
    pub show_rotate_button: OverlayVisibility,
    /// Video-Steuerung oben mittig (Play/Pause, Replay, Ton, Zeit, E-96, E-104).
    #[serde(default = "default_overlay_on_tap")]
    pub show_video_controls: OverlayVisibility,
    /// Hinweis, wenn Fotos auf Freigabe warten (F4, E-31).
    ///
    /// Abschaltbar, weil eine dauerhafte Einblendung der Ruhe des Entwurfs
    /// widerspricht (E-13). Wer den Rahmen puristisch will, sieht die
    /// wartenden Fotos nur im Bild-Browser.
    #[serde(default = "default_true")]
    pub show_quarantine_hint: bool,
    /// Ziffern oder Zeiger für die Uhr über dem Foto (E-20).
    #[serde(default)]
    pub clock_style: ClockStyle,
    /// Position der Gruppe „Uhr & Datum“ (E-90).
    #[serde(default = "default_clock_zone")]
    pub clock_zone: OverlayZone,
    /// Position der Gruppe „Bildinfos“ (E-90).
    #[serde(default = "default_caption_zone")]
    pub caption_zone: OverlayZone,
    /// Größenstufe der Gruppe „Uhr & Datum“ (E-90).
    #[serde(default)]
    pub clock_scale: OverlayScale,
    /// Größenstufe der Gruppe „Bildinfos“ (E-90).
    #[serde(default)]
    pub caption_scale: OverlayScale,
    /// Zeitfenster für den Moment-Streifen (E-91).
    #[serde(default)]
    pub moment_window: MomentWindow,
    /// Maximale Anzahl Bilder im Moment-Streifen (E-91: 10 / 30 / 50).
    #[serde(default = "default_moment_limit")]
    pub moment_limit: u32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            show_clock: OverlayVisibility::On,
            show_date: OverlayVisibility::On,
            show_file_name: OverlayVisibility::Off,
            show_taken_at: OverlayVisibility::Off,
            show_folder_name: OverlayVisibility::Off,
            show_location: OverlayVisibility::Off,
            pixel_shift: true,
            show_settings_button: OverlayVisibility::On,
            show_exclude_button: OverlayVisibility::On,
            show_rotate_button: OverlayVisibility::OnTap,
            show_video_controls: OverlayVisibility::OnTap,
            show_quarantine_hint: true,
            clock_style: ClockStyle::Digital,
            clock_zone: OverlayZone::BottomLeft,
            caption_zone: OverlayZone::BottomRight,
            clock_scale: OverlayScale::Medium,
            caption_scale: OverlayScale::Medium,
            moment_window: MomentWindow::Hour1,
            moment_limit: 10,
        }
    }
}

// ── Dauerbetrieb ─────────────────────────────────────────────────────────────

/// Zeitplan mit Aktiv-Zeiten (FA-52) und Nachtmodus (FA-54).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleConfig {
    pub enabled: bool,
    /// Beginn der Aktivzeit als "HH:MM" in lokaler Zeit.
    pub active_from: String,
    /// Ende der Aktivzeit als "HH:MM". Ein Wert kleiner als `active_from`
    /// bedeutet einen über Mitternacht laufenden Zeitraum.
    pub active_to: String,
    /// Statt komplett schwarz eine gedimmte Uhr zeigen (FA-54).
    pub night_clock: bool,
    /// Ziffern oder Zeiger für die Nachtuhr (E-20).
    #[serde(default)]
    pub night_clock_style: ClockStyle,
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            active_from: "07:00".into(),
            active_to: "22:00".into(),
            night_clock: true,
            night_clock_style: ClockStyle::Digital,
        }
    }
}

/// Helligkeitssteuerung (FA-53).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrightnessConfig {
    /// Zielhelligkeit in Prozent (1..=100).
    pub level: u8,
    /// Abendliche Absenkung aktiv.
    pub auto_dim: bool,
    /// Uhrzeit "HH:MM", ab der abgesenkt wird.
    pub dim_from: String,
    /// Abgesenkte Helligkeit in Prozent.
    pub dim_level: u8,
    /// Das Gerät regelt die Helligkeit selbst (E-22).
    ///
    /// Die App setzt dann keine Fensterhelligkeit mehr, sodass die
    /// Systemautomatik greift. Der Nachtmodus bleibt davon unberührt: FA-52
    /// ist ein MUSS und würde sonst nachts einen hell leuchtenden Rahmen
    /// stehen lassen.
    #[serde(default)]
    pub device_controlled: bool,
}

impl Default for BrightnessConfig {
    fn default() -> Self {
        Self {
            level: 100,
            auto_dim: false,
            dim_from: "20:00".into(),
            dim_level: 40,
            device_controlled: false,
        }
    }
}

/// Cache- und Prefetch-Parameter (FA-27, FA-31, NF-12).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheConfig {
    /// Obergrenze des rotierenden Caches in Bytes. Standard 2 GB.
    pub max_bytes: u64,
    /// Anzahl vorausgeladener Bilder (FA-31).
    pub prefetch_count: u8,
    /// Zielbreite der Cache-Ablage in Pixeln (NF-12).
    pub target_width: u32,
    /// Zielhöhe der Cache-Ablage in Pixeln.
    pub target_height: u32,
    /// JPEG-Qualität der Cache-Ablage (1..=100).
    pub jpeg_quality: u8,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            max_bytes: 2 * 1024 * 1024 * 1024,
            prefetch_count: 5,
            target_width: 2560,
            target_height: 1600,
            jpeg_quality: 85,
        }
    }
}

/// Heimnetz-Steuerung über REST (FA-55, E-09).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteConfig {
    pub enabled: bool,
    pub port: u16,
    /// Optionales Bearer-Token. Leer = keine Authentifizierung im Heimnetz.
    pub token: String,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 8127,
            token: String::new(),
        }
    }
}

/// Der Rahmen als DLNA-Medienrenderer (E-47).
///
/// Voreingestellt **an**, anders als die REST-Steuerung: der Sinn der Sache
/// ist, dass Home Assistant den Rahmen ohne einen Handgriff findet. Was das
/// preisgibt, ist Bedienung im eigenen Netz — Diashow, Bildwechsel,
/// Helligkeit, Nachtmodus — und das laufende Foto als Cover. Keine Daten,
/// keine Einstellungen, kein Sync. Wer das nicht will, schaltet es aus.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpnpConfig {
    pub enabled: bool,
    /// HTTP-Port fuer Beschreibung, Steuerung und Cover. SSDP selbst laeuft
    /// immer auf 1900, das gibt der Standard vor.
    pub port: u16,
    /// Eindeutige Kennung `uuid:…`. Wird beim ersten Laden erzeugt und dann
    /// behalten — Home Assistant erkennt den Rahmen daran wieder. Ein neuer
    /// Wert je Start hiesse jeden Tag ein „neues Geraet".
    pub udn: String,
    /// Wie der Rahmen sich in Home Assistant nennt.
    pub friendly_name: String,
}

impl Default for UpnpConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 8128,
            // Leer heisst: beim naechsten `clamp` erzeugen und speichern.
            udn: String::new(),
            friendly_name: "Slowshow".into(),
        }
    }
}

/// MQTT-Anbindung an Home Assistant (FA-55).
///
/// Das Passwort steht bewusst nicht hier, sondern verschluesselt in der
/// Zugangsdatenablage (NF-05) — sonst landete es beim Konfigurationsexport
/// aus FA-45 im Klartext.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MqttConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub username: String,
    /// Wurzel aller Topics. Bei mehreren Rahmen im Haus je Geraet ein eigener.
    pub base_topic: String,
    /// Entitaeten in Home Assistant selbst anmelden.
    pub discovery: bool,
    pub discovery_prefix: String,
}

impl Default for MqttConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 1883,
            username: String::new(),
            base_topic: "slowshow".into(),
            discovery: true,
            discovery_prefix: "homeassistant".into(),
        }
    }
}

// ── Smart-Home-Ansicht ───────────────────────────────────────────────────────

/// Ecke, in der der Zurück-Knopf über der Smart-Home-Ansicht steht (FA-46, E-74).
///
/// Voreinstellung oben rechts: die Seitenleiste des geplanten
/// Home-Assistant-Dashboards liegt links, der Knopf soll dort nichts
/// verdecken. Oben rechts sitzt in der Diashow auch das Zahnrad (E-19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ButtonCorner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Smart-Home-Oberfläche als Vollbild über der Diashow (FA-46, E-72 bis E-79).
///
/// `default` am Typ statt an jedem Feld: eine Konfiguration von vor FA-46
/// kennt den Block nicht, eine von Hand bearbeitete vielleicht nur einzelne
/// Felder — beide sollen laden (NF-10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SmartHomeConfig {
    /// Adresse der Oberfläche, nur `http` und `https`. Leer heißt aus.
    pub url: String,
    /// Rückkehr zur Diashow nach so vielen Sekunden ohne Berührung (E-74, E-76).
    pub timeout_seconds: u32,
    /// Kleiner Knopf „Diashow“ über der Seite (E-74).
    pub show_back_button: bool,
    /// Ecke des Knopfs (E-74).
    pub back_button_corner: ButtonCorner,
}

impl Default for SmartHomeConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            timeout_seconds: crate::smart_home::TIMEOUT_DEFAULT_SECS,
            show_back_button: true,
            back_button_corner: ButtonCorner::TopRight,
        }
    }
}

impl SmartHomeConfig {
    /// Ist die Ansicht eingerichtet? Erst dann öffnet der Tipp in die Mitte sie.
    pub fn is_enabled(&self) -> bool {
        !self.url.is_empty()
    }

    /// Wertebereiche erzwingen (FA-46).
    ///
    /// Eine Adresse, die nicht mit `http` oder `https` beginnt, wird geleert
    /// statt gespeichert: `javascript:`, `file:` oder `intent:` in einer
    /// Vollbild-WebView mit JavaScript wären ein Weg, beliebigen Code oder
    /// App-Dateien in den Rahmen zu holen.
    pub fn clamp(&mut self) {
        self.url = crate::smart_home::sanitize_url(&self.url);
        self.timeout_seconds = self.timeout_seconds.clamp(
            crate::smart_home::TIMEOUT_MIN_SECS,
            crate::smart_home::TIMEOUT_MAX_SECS,
        );
    }
}

// ── Gesamtkonfiguration ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// Anzeigedauer je Bild in Sekunden. Zulässig 5..=1800 (FA-02).
    #[serde(default = "default_interval")]
    pub interval_seconds: u32,
    #[serde(default)]
    pub order: PlayOrder,
    #[serde(default)]
    pub fit_mode: FitMode,
    #[serde(default)]
    pub transition: TransitionConfig,
    #[serde(default)]
    pub overlays: OverlayConfig,
    #[serde(default)]
    pub schedule: ScheduleConfig,
    #[serde(default)]
    pub brightness: BrightnessConfig,
    #[serde(default)]
    pub cache: CacheConfig,
    #[serde(default)]
    pub remote: RemoteConfig,
    #[serde(default)]
    pub mqtt: MqttConfig,
    #[serde(default)]
    pub upnp: UpnpConfig,
    /// Smart-Home-Ansicht hinter dem Tipp in die Mitte (FA-46).
    #[serde(default)]
    pub smart_home: SmartHomeConfig,
    /// Zwei Hochformatbilder nebeneinander (FA-08).
    #[serde(default)]
    pub pair_mode: bool,
    /// Umgang mit Hochkant- & Extremformaten bei „Ausfüllen“ (E-93).
    #[serde(default)]
    pub portrait_mode: Option<PortraitMode>,
    /// Langsames Zoomen/Schwenken (FA-10).
    #[serde(default)]
    pub ken_burns: bool,
    /// Intelligenter Bildausschnitt via Gesichtserkennung & Saliency (E-92).
    #[serde(default = "default_true")]
    pub smart_crop: bool,
    /// Kurze Videoclips (MP4, MOV, WebM) in der Diashow abspielen (FA-11, E-88).
    #[serde(default)]
    pub include_videos: bool,
    /// Videos automatisch abspielen (true) oder als Standbild im Foto-Intervall zeigen (E-104).
    #[serde(default = "default_true")]
    pub video_autoplay: bool,
    /// Maximale Dateigröße eines gecachten Videos in Bytes (E-88, Standard 50 MB).
    #[serde(default = "default_max_video_bytes")]
    pub max_video_bytes: u64,
    /// Einstellungen erst nach langem Druck erreichbar (FA-43).
    #[serde(default = "default_true")]
    pub protect_settings: bool,
    /// Ausrichtung des Rahmens (E-26).
    #[serde(default)]
    pub orientation: Orientation,
    /// Feineinstellungen der Wiedergabe (E-29).
    #[serde(default)]
    pub playback: PlaybackConfig,
    /// Auswahl, welche Bilder laufen (F5).
    #[serde(default)]
    pub filter: PlaybackFilter,
    /// Oberflächensprache: "auto" | "de" | "en" (NF-09).
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub sources: Vec<Source>,
}

fn default_interval() -> u32 {
    30
}

fn default_true() -> bool {
    true
}

fn default_language() -> String {
    "auto".into()
}

/// Standard-Größenlimit je Video (E-88): 50 MB.
pub const DEFAULT_MAX_VIDEO_BYTES: u64 = 50 * 1024 * 1024;
const MIN_VIDEO_BYTES: u64 = 5 * 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 1024 * 1024 * 1024;

fn default_max_video_bytes() -> u64 {
    DEFAULT_MAX_VIDEO_BYTES
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            interval_seconds: default_interval(),
            order: PlayOrder::default(),
            fit_mode: FitMode::default(),
            transition: TransitionConfig::default(),
            overlays: OverlayConfig::default(),
            schedule: ScheduleConfig::default(),
            brightness: BrightnessConfig::default(),
            cache: CacheConfig::default(),
            remote: RemoteConfig::default(),
            mqtt: MqttConfig::default(),
            upnp: UpnpConfig::default(),
            smart_home: SmartHomeConfig::default(),
            pair_mode: false,
            portrait_mode: None,
            ken_burns: false,
            smart_crop: true,
            include_videos: false,
            video_autoplay: true,
            max_video_bytes: default_max_video_bytes(),
            protect_settings: true,
            orientation: Orientation::default(),
            playback: PlaybackConfig::default(),
            filter: PlaybackFilter::default(),
            language: default_language(),
            sources: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Effektiver Modus für Hochkant- und Extremformate (E-93).
    ///
    /// Ältere Konfigurationen ohne `portrait_mode` fallen abwärtskompatibel
    /// auf `pair_mode` zurück (`true` → `Pair`, `false` → `Fill`).
    pub fn effective_portrait_mode(&self) -> PortraitMode {
        self.portrait_mode.unwrap_or(if self.pair_mode {
            PortraitMode::Pair
        } else {
            PortraitMode::Fill
        })
    }

    /// Erzwingt die im Lastenheft festgelegten Wertebereiche.
    ///
    /// Wird nach jedem Laden und vor jedem Schreiben angewandt, damit weder eine
    /// von Hand bearbeitete Datei noch ein REST-Aufruf (FA-55) unsinnige Werte setzt.
    pub fn clamp(&mut self) {
        // E-93: `portrait_mode` und `pair_mode` synchron halten.
        let mode = self.effective_portrait_mode();
        self.portrait_mode = Some(mode);
        self.pair_mode = mode == PortraitMode::Pair;
        // FA-02: mindestens 5 Sekunden bis 30 Minuten.
        self.interval_seconds = self.interval_seconds.clamp(5, 1800);
        self.transition.duration_ms = self.transition.duration_ms.clamp(100, 10_000);
        // NF-03: der Prefetch-Puffer darf den RAM nicht gefährden.
        self.cache.prefetch_count = self.cache.prefetch_count.clamp(1, 12);
        self.cache.jpeg_quality = self.cache.jpeg_quality.clamp(40, 100);
        self.cache.target_width = self.cache.target_width.clamp(640, 4096);
        self.cache.target_height = self.cache.target_height.clamp(480, 4096);
        // Unter 128 MB wäre der Ringpuffer nicht sinnvoll befüllbar.
        self.cache.max_bytes = self.cache.max_bytes.max(128 * 1024 * 1024);
        // Videolimit zwischen 5 MB und 1 GB (E-88).
        self.max_video_bytes = self.max_video_bytes.clamp(MIN_VIDEO_BYTES, MAX_VIDEO_BYTES);
        self.brightness.level = self.brightness.level.clamp(1, 100);
        self.brightness.dim_level = self.brightness.dim_level.clamp(1, 100);
        if self.mqtt.port == 0 {
            self.mqtt.port = 1883;
        }
        if self.mqtt.base_topic.trim().is_empty() {
            self.mqtt.base_topic = "slowshow".into();
        }
        if self.upnp.port == 0 {
            self.upnp.port = 8128;
        }
        if self.upnp.friendly_name.trim().is_empty() {
            self.upnp.friendly_name = "Slowshow".into();
        }
        if self.upnp.udn.trim().is_empty() {
            self.upnp.udn = format!("uuid:{}", crate::upnp::new_uuid());
        }
        // FA-46: nur http(s), Rückkehrzeit in ihrer Spanne (E-76).
        self.smart_home.clamp();
        // E-90: beide Overlay-Gruppen bleiben auf getrennten Zonen.
        if self.overlays.clock_zone == self.overlays.caption_zone {
            self.overlays.caption_zone = if self.overlays.clock_zone == OverlayZone::BottomRight {
                OverlayZone::BottomLeft
            } else {
                OverlayZone::BottomRight
            };
        }
        // E-91: Anzahl Bilder im Moment-Streifen auf 10..=50 begrenzen.
        self.overlays.moment_limit = self.overlays.moment_limit.clamp(10, 50);
        for s in &mut self.sources {
            s.sync_interval_minutes = s.sync_interval_minutes.clamp(5, 10_080);
            // E-70: die abgeleiteten Werte festschreiben, damit die Datei ab
            // dem naechsten Schreiben ausdrueckt, was gilt.
            s.include_root = Some(s.include_root());
            s.include_new_subfolders = Some(s.include_new_subfolders());
        }
    }
}

// ── Quellen ──────────────────────────────────────────────────────────────────

/// Quellentyp (FA-20, FA-21, FA-23).
///
/// SMB fehlt bewusst (E-02), Google Photos ebenfalls (E-08).
///
/// **`rename_all` steht bewusst zweimal hier.** Am Enum benennt es nur die
/// *Variantennamen* um (`WebDav` -> `webDav`), nicht die Felder innerhalb der
/// Varianten. Ohne die Attribute an jeder Variante erwartet Rust `saf_uri`,
/// während das Frontend `safUri` schickt — jedes Anlegen einer Quelle
/// scheiterte dann beim Deserialisieren. Die Tests unten halten beide
/// Richtungen fest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SourceKind {
    /// Lokaler Ordner über das Storage Access Framework (FA-20).
    ///
    /// Die Aufzählung läuft im Frontend über das SAF-Plugin, die Bytes kommen
    /// per `ingest_image` ins Rust-Backend — SAF ist nur über die Android-Brücke
    /// erreichbar (R-06).
    #[serde(rename_all = "camelCase")]
    Local {
        /// Serialisierte SAF-URI der dauerhaft freigegebenen Ordnerauswahl.
        saf_uri: String,
        /// Anzeigename des Ordners.
        display_path: String,
    },
    /// NAS über WebDAV (FA-21).
    #[serde(rename_all = "camelCase")]
    WebDav {
        url: String,
        username: String,
        /// Schlüssel in den verschlüsselt abgelegten Zugangsdaten (NF-05).
        password_ref: String,
        /// Selbstsignierte Zertifikate im Heimnetz akzeptieren.
        #[serde(default)]
        allow_insecure_tls: bool,
    },
    /// Nextcloud Photos-Album über den Photos-WebDAV-Endpunkt (FA-23, E-03).
    #[serde(rename_all = "camelCase")]
    Nextcloud {
        url: String,
        username: String,
        password_ref: String,
        /// Albumname unter `remote.php/dav/photos/{user}/albums/`.
        album: String,
        /// Bilder über die Preview-API in displaygerechter Größe holen.
        /// Entlastet NF-12 und löst HEIC serverseitig (FA-09, E-04).
        #[serde(default = "default_true")]
        use_preview_api: bool,
        #[serde(default)]
        allow_insecure_tls: bool,
    },
    /// Postfach, aus dem Fotos per Mail eintreffen (E-30).
    ///
    /// Als vierte Quellenart und nicht als zweiter Bestand (E-28): damit
    /// greifen Ringpuffer, Bild-Browser, Filter und Diashow ohne Änderung, und
    /// „Quelle deaktivieren" bedeutet auch hier das Erwartete.
    ///
    /// Ein Postfach je Rahmen — die Oberfläche lässt kein zweites zu.
    #[serde(rename_all = "camelCase")]
    Mail {
        host: String,
        #[serde(default = "default_imap_port")]
        port: u16,
        username: String,
        /// Schlüssel in den verschlüsselt abgelegten Zugangsdaten (NF-05).
        password_ref: String,
        #[serde(default = "default_mail_folder")]
        folder: String,
        /// Absender, deren Fotos direkt in die Diashow gehen (F4).
        ///
        /// Wer nicht darin steht, landet in Quarantäne. Die Liste wächst durch
        /// Freigeben am Rahmen — beim ersten Foto einer Person einmal tippen.
        #[serde(default)]
        allowed_senders: Vec<String>,
        /// Auch bekannte Absender erst in Quarantäne legen (F4, optional).
        #[serde(default)]
        quarantine_all: bool,
        /// Obergrenze je Anhang in Bytes (Papier 1.3).
        #[serde(default = "default_max_attachment")]
        max_attachment_bytes: u64,
        /// Wie viele Mails je Stunde höchstens verarbeitet werden (F4).
        #[serde(default = "default_max_mails_per_hour")]
        max_mails_per_hour: u32,
        /// Ablagequalität (E-30).
        #[serde(default)]
        quality: MailQuality,
        /// Auch bereits gelesene Nachrichten holen (E-34).
        ///
        /// Voreinstellung `false`, also der bisherige Betrieb: nur Ungelesenes.
        /// Eingeschaltet sieht der Abruf den ganzen Ordner durch — nötig, wenn
        /// zwei Rahmen an demselben Postfach hängen, denn der erste markiert
        /// jede Mail als gelesen und nähme sie dem zweiten sonst weg.
        ///
        /// `#[serde(default)]`, damit vorhandene Konfigurationen ohne dieses
        /// Feld weiter lesbar bleiben (NF-10).
        #[serde(default)]
        include_seen: bool,
    },
}

/// Ablagequalität für Mail-Fotos (E-30).
///
/// Drei JPEG-Stufen statt der Stufe „Sparsam (WebP)" aus dem Papier: der
/// WebP-Encoder des `image`-Crates kann ausschließlich verlustfrei, und
/// verlustfreies WebP eines Fotos ist *größer* als ein JPEG mit Qualität 85 —
/// „Sparsam" wäre also die verschwenderischste Stufe gewesen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MailQuality {
    /// Kleinere Zielgröße und stärkere Kompression.
    Frugal,
    #[default]
    Standard,
    /// Volle Zielgröße, schwache Kompression.
    Original,
}

impl MailQuality {
    /// Zielmaße und JPEG-Qualität für die Cache-Ablage (NF-12).
    ///
    /// `base` ist die Zielgröße aus der Cache-Konfiguration; die Stufen
    /// skalieren relativ dazu, damit ein anderes Display nicht drei feste
    /// Werte falsch macht.
    pub fn targets(self, base_w: u32, base_h: u32) -> (u32, u32, u8) {
        match self {
            MailQuality::Frugal => (base_w * 3 / 4, base_h * 3 / 4, 70),
            MailQuality::Standard => (base_w, base_h, 85),
            MailQuality::Original => (base_w, base_h, 95),
        }
    }
}

fn default_imap_port() -> u16 {
    993
}

fn default_mail_folder() -> String {
    "INBOX".into()
}

/// 25 MB — die Vorgabe aus dem Papier.
fn default_max_attachment() -> u64 {
    25 * 1024 * 1024
}

fn default_max_mails_per_hour() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub kind: SourceKind,
    /// Fließt die Quelle in die Diashow ein? (FA-25)
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Ausdruecklich angeschaltete Unterordner (FA-29, E-70).
    ///
    /// Bis E-70 die einzige Angabe: „nur diese", leer = alle. Seitdem eine von
    /// zwei Listen; welche Regel gilt, steht in [`crate::sources::filter`].
    #[serde(default)]
    pub subfolders: Vec<String>,
    /// Ausdruecklich abgeschaltete Unterordner (E-70) — etwa WhatsApps
    /// `Sent` und `Private`.
    #[serde(default)]
    pub excluded_subfolders: Vec<String>,
    /// Bilder direkt im gewaehlten Ordner (E-70). `None` nur in Dateien von
    /// vor E-70, siehe [`Source::include_root`].
    #[serde(default)]
    pub include_root: Option<bool>,
    /// Neue Unterordner automatisch aufnehmen (E-70). `None` wie oben.
    #[serde(default)]
    pub include_new_subfolders: Option<bool>,
    /// Videos aus dieser Quelle einbeziehen (E-88). `None` übernimmt die globale Einstellung.
    #[serde(default)]
    pub include_videos: Option<bool>,
    /// Mindestauflösung in Pixeln; darunter wird verworfen (FA-29). 0 = aus.
    #[serde(default)]
    pub min_width: u32,
    #[serde(default)]
    pub min_height: u32,
    /// Sync-Intervall in Minuten (FA-28).
    #[serde(default = "default_sync_interval")]
    pub sync_interval_minutes: u64,
    /// Unix-Zeitstempel des letzten erfolgreichen Syncs.
    #[serde(default)]
    pub last_sync: Option<i64>,
}

fn default_sync_interval() -> u64 {
    360
}

impl Source {
    /// Zaehlen die Bilder direkt im gewaehlten Ordner? (E-70)
    ///
    /// Vor E-70 hiess ein gesetzter Filter „nur diese Unterordner", und die
    /// Wurzel fiel dabei weg; ohne Filter zaehlte alles. Genau das leitet der
    /// Rueckfall ab, damit eine alte Konfiguration dasselbe zeigt wie vorher.
    pub fn include_root(&self) -> bool {
        self.include_root.unwrap_or(self.subfolders.is_empty())
    }

    /// Kommen Unterordner ohne eigene Entscheidung dazu? (E-70)
    ///
    /// Rueckfall wie bei [`Self::include_root`]: ein alter Filter war eine
    /// Positivliste, neue Ordner blieben draussen.
    pub fn include_new_subfolders(&self) -> bool {
        self.include_new_subfolders
            .unwrap_or(self.subfolders.is_empty())
    }

    /// Bezieht diese Quelle Videos ein (E-88)? Global ist Master-Schalter:
    /// ist er aus, liefert keine Quelle Videos; ist er an, gilt der Quellenwert
    /// (Standard `true`, solange nicht ausdrücklich abgeschaltet).
    pub fn includes_videos(&self, global_enabled: bool) -> bool {
        global_enabled && self.include_videos.unwrap_or(true)
    }

    /// Nur entfernte Quellen holt der Rust-Sync selbst ab; lokale Ordner treibt
    /// das Frontend, weil SAF ausschließlich über die Android-Brücke erreichbar ist.
    pub fn is_remote(&self) -> bool {
        !matches!(self.kind, SourceKind::Local { .. })
    }

    /// Ist der nächste Sync fällig? (FA-28)
    pub fn is_sync_due(&self, now: i64) -> bool {
        match self.last_sync {
            None => true,
            Some(last) => now - last >= (self.sync_interval_minutes as i64) * 60,
        }
    }

    /// Erfüllt ein Bild die Mindestauflösung dieser Quelle? (FA-29)
    pub fn meets_min_resolution(&self, width: u32, height: u32) -> bool {
        width >= self.min_width && height >= self.min_height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webdav_source() -> Source {
        Source {
            id: "a".into(),
            name: "A".into(),
            kind: SourceKind::WebDav {
                url: "https://nas.local/dav".into(),
                username: "u".into(),
                password_ref: "r".into(),
                allow_insecure_tls: false,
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

    #[test]
    fn clamp_haelt_intervall_in_den_grenzen_aus_fa_02() {
        let mut c = AppConfig {
            interval_seconds: 1,
            ..Default::default()
        };
        c.clamp();
        assert_eq!(c.interval_seconds, 5, "Untergrenze 5 Sekunden");

        let mut c = AppConfig {
            interval_seconds: 99_999,
            ..Default::default()
        };
        c.clamp();
        assert_eq!(c.interval_seconds, 1800, "Obergrenze 30 Minuten");
    }

    #[test]
    fn clamp_begrenzt_prefetch_wegen_nf_03() {
        let mut c = AppConfig::default();
        c.cache.prefetch_count = 200;
        c.clamp();
        assert_eq!(c.cache.prefetch_count, 12);
    }

    #[test]
    fn overlay_visibility_liest_booleans_und_strings_e_87() {
        let json = r#"{
            "showClock": true,
            "showDate": false,
            "showFileName": "onTap",
            "showTakenAt": "on",
            "showFolderName": "off",
            "pixelShift": true
        }"#;
        let o: OverlayConfig = serde_json::from_str(json).expect("muss lesen");
        assert_eq!(o.show_clock, OverlayVisibility::On);
        assert_eq!(o.show_date, OverlayVisibility::Off);
        assert_eq!(o.show_file_name, OverlayVisibility::OnTap);
        assert_eq!(o.show_taken_at, OverlayVisibility::On);
        assert_eq!(o.show_folder_name, OverlayVisibility::Off);
        assert_eq!(o.show_settings_button, OverlayVisibility::On);
        assert_eq!(o.show_exclude_button, OverlayVisibility::On);
        assert_eq!(o.show_rotate_button, OverlayVisibility::OnTap);
        assert_eq!(o.show_video_controls, OverlayVisibility::OnTap);
        assert!(AppConfig::default().video_autoplay);
    }

    #[test]
    fn portrait_mode_bleibt_kompatibel_zu_pair_mode_e_93() {
        let mut legacy_pair: AppConfig =
            serde_json::from_str(r#"{ "pairMode": true }"#).expect("muss lesen");
        assert_eq!(legacy_pair.effective_portrait_mode(), PortraitMode::Pair);
        legacy_pair.clamp();
        assert_eq!(legacy_pair.portrait_mode, Some(PortraitMode::Pair));
        assert!(legacy_pair.pair_mode);

        let mut legacy_fill: AppConfig =
            serde_json::from_str(r#"{ "pairMode": false }"#).expect("muss lesen");
        assert_eq!(legacy_fill.effective_portrait_mode(), PortraitMode::Fill);
        legacy_fill.clamp();
        assert_eq!(legacy_fill.portrait_mode, Some(PortraitMode::Fill));
        assert!(!legacy_fill.pair_mode);

        let mut blur: AppConfig =
            serde_json::from_str(r#"{ "portraitMode": "blur", "pairMode": true }"#)
                .expect("muss lesen");
        blur.clamp();
        assert_eq!(blur.portrait_mode, Some(PortraitMode::Blur));
        assert!(!blur.pair_mode);
    }

    #[test]
    fn clamp_erzwingt_cache_mindestgroesse() {
        let mut c = AppConfig::default();
        c.cache.max_bytes = 1024;
        c.clamp();
        assert_eq!(c.cache.max_bytes, 128 * 1024 * 1024);
    }

    #[test]
    fn config_laedt_aus_teilweiser_json_dank_serde_default() {
        // Simuliert eine ältere config.json nach einem App-Update (NF-10).
        let json = r#"{ "intervalSeconds": 45 }"#;
        let c: AppConfig = serde_json::from_str(json).expect("Teilkonfiguration muss laden");
        assert_eq!(c.interval_seconds, 45);
        assert_eq!(
            c.cache.prefetch_count, 5,
            "fehlende Felder kommen aus Default"
        );
        assert!(c.sources.is_empty());
    }

    #[test]
    fn uhrstil_faellt_ohne_feld_auf_digital_zurueck_e_20() {
        // Eine config.json, die vor E-20 geschrieben wurde, kennt weder
        // `clockStyle` noch `nightClockStyle`. Beide müssen dann auf der
        // bisherigen Darstellung landen — ein Update darf das Aussehen des
        // Rahmens nicht von sich aus ändern (NF-10).
        let json = r#"{ "overlays": { "showClock": true, "showDate": true,
                                      "showFileName": false, "showTakenAt": false,
                                      "pixelShift": true },
                        "schedule": { "enabled": true, "activeFrom": "07:00",
                                      "activeTo": "22:00", "nightClock": true } }"#;
        let c: AppConfig = serde_json::from_str(json).expect("Altkonfiguration muss laden");
        assert_eq!(c.overlays.clock_style, ClockStyle::Digital);
        assert_eq!(c.schedule.night_clock_style, ClockStyle::Digital);
    }

    #[test]
    fn uhrstil_wird_als_camel_case_uebertragen_e_20() {
        // Das Frontend liest die Werte als String-Literale ('digital' |
        // 'analog') aus `types.ts`. Weicht die Schreibweise ab, greift dort
        // stumm der Digital-Zweig.
        let mut c = AppConfig::default();
        c.overlays.clock_style = ClockStyle::Analog;
        c.schedule.night_clock_style = ClockStyle::Analog;
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains(r#""clockStyle":"analog""#), "{json}");
        assert!(json.contains(r#""nightClockStyle":"analog""#), "{json}");
    }

    #[test]
    fn config_roundtrip_ueber_json() {
        let mut c = AppConfig::default();
        c.sources.push(webdav_source());
        let json = serde_json::to_string(&c).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.sources.len(), 1);
        assert!(back.sources[0].is_remote());
    }

    #[test]
    fn sync_faellig_wenn_nie_synchronisiert() {
        let s = webdav_source();
        assert!(s.is_sync_due(0));
        assert!(s.is_remote());

        let s2 = Source {
            last_sync: Some(1000),
            ..s
        };
        assert!(!s2.is_sync_due(1000 + 59 * 60));
        assert!(s2.is_sync_due(1000 + 60 * 60));
    }

    #[test]
    fn quelle_laedt_aus_dem_json_das_das_frontend_schickt() {
        // Genau die Form, die src/lib/types.ts erzeugt. Der Test existiert,
        // weil serdes `rename_all` am Enum nur die Variantennamen umbenennt,
        // nicht die Felder der Varianten — ohne Attribut an jeder Variante
        // erwartet Rust `saf_uri`, das Frontend schickt aber `safUri`, und
        // `add_source` scheitert beim Deserialisieren.
        let json = r#"{
            "id": "src-1",
            "name": "Tablet",
            "kind": { "type": "local", "safUri": "{}", "displayPath": "DCIM" },
            "enabled": true,
            "subfolders": [],
            "minWidth": 0,
            "minHeight": 0,
            "syncIntervalMinutes": 360,
            "lastSync": null
        }"#;
        let s: Source = serde_json::from_str(json).expect("lokale Quelle muss laden");
        match s.kind {
            SourceKind::Local {
                saf_uri,
                display_path,
            } => {
                assert_eq!(saf_uri, "{}");
                assert_eq!(display_path, "DCIM");
            }
            other => panic!("Local erwartet, war {other:?}"),
        }
    }

    #[test]
    fn alter_unterordner_filter_behaelt_seine_bedeutung_e_70() {
        // Datei von vor E-70: nur `subfolders`, keine der neuen Felder.
        let json = |filter: &str| {
            format!(
                r#"{{"id": "s", "name": "S",
                    "kind": {{ "type": "local", "safUri": "{{}}", "displayPath": "DCIM" }},
                    "subfolders": {filter}}}"#
            )
        };
        let mit: Source = serde_json::from_str(&json(r#"["Urlaub"]"#)).unwrap();
        assert!(
            !mit.include_root(),
            "mit Filter fielen die Wurzeldateien weg"
        );
        assert!(
            !mit.include_new_subfolders(),
            "und neue Ordner blieben draussen"
        );
        assert!(mit.excluded_subfolders.is_empty());

        let ohne: Source = serde_json::from_str(&json("[]")).unwrap();
        assert!(ohne.include_root());
        assert!(ohne.include_new_subfolders());
    }

    #[test]
    fn clamp_schreibt_die_abgeleitete_auswahl_fest_e_70() {
        let mut cfg = AppConfig::default();
        let mut s = webdav_source();
        s.subfolders = vec!["Urlaub".into()];
        cfg.sources = vec![s];
        cfg.clamp();
        assert_eq!(cfg.sources[0].include_root, Some(false));
        assert_eq!(cfg.sources[0].include_new_subfolders, Some(false));

        let text = serde_json::to_string(&cfg.sources[0]).unwrap();
        assert!(text.contains(r#""excludedSubfolders":[]"#), "{text}");
        assert!(text.contains(r#""includeRoot":false"#), "{text}");
        assert!(text.contains(r#""includeNewSubfolders":false"#), "{text}");
    }

    #[test]
    fn webdav_quelle_laedt_aus_frontend_json() {
        let json = r#"{
            "id": "src-2",
            "name": "NAS",
            "kind": {
                "type": "webDav",
                "url": "https://nas.local/dav",
                "username": "u",
                "passwordRef": "src-2",
                "allowInsecureTls": true
            },
            "enabled": true,
            "subfolders": ["Urlaub"],
            "minWidth": 1024,
            "minHeight": 768,
            "syncIntervalMinutes": 60,
            "lastSync": null
        }"#;
        let s: Source = serde_json::from_str(json).expect("WebDAV-Quelle muss laden");
        match s.kind {
            SourceKind::WebDav {
                password_ref,
                allow_insecure_tls,
                ..
            } => {
                assert_eq!(password_ref, "src-2");
                assert!(allow_insecure_tls);
            }
            other => panic!("WebDav erwartet, war {other:?}"),
        }
    }

    #[test]
    fn nextcloud_quelle_laedt_aus_frontend_json() {
        let json = r#"{
            "id": "src-3",
            "name": "Cloud",
            "kind": {
                "type": "nextcloud",
                "url": "https://cloud.example.org",
                "username": "kevin",
                "passwordRef": "src-3",
                "album": "Sommer",
                "usePreviewApi": true,
                "allowInsecureTls": false
            },
            "enabled": true,
            "subfolders": [],
            "minWidth": 0,
            "minHeight": 0,
            "syncIntervalMinutes": 360,
            "lastSync": null
        }"#;
        let s: Source = serde_json::from_str(json).expect("Nextcloud-Quelle muss laden");
        match s.kind {
            SourceKind::Nextcloud {
                album,
                use_preview_api,
                ..
            } => {
                assert_eq!(album, "Sommer");
                assert!(use_preview_api);
            }
            other => panic!("Nextcloud erwartet, war {other:?}"),
        }
    }

    #[test]
    fn quelle_wird_so_geschrieben_wie_das_frontend_sie_liest() {
        // Gegenrichtung: get_config muss camelCase liefern, sonst kann die
        // Oberflaeche eine gespeicherte Quelle nicht mehr anzeigen.
        let s = Source {
            kind: SourceKind::Local {
                saf_uri: "{}".into(),
                display_path: "DCIM".into(),
            },
            ..webdav_source()
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"safUri\""), "war: {json}");
        assert!(json.contains("\"displayPath\""), "war: {json}");
        assert!(!json.contains("saf_uri"), "war: {json}");
    }

    #[test]
    fn lokale_quelle_ist_nicht_remote() {
        let s = Source {
            kind: SourceKind::Local {
                saf_uri: "{}".into(),
                display_path: "DCIM/Familie".into(),
            },
            ..webdav_source()
        };
        assert!(!s.is_remote());
    }

    #[test]
    fn mindestaufloesung_filtert_fa_29() {
        let s = Source {
            min_width: 1024,
            min_height: 768,
            ..webdav_source()
        };
        assert!(s.meets_min_resolution(1920, 1080));
        assert!(s.meets_min_resolution(1024, 768));
        assert!(!s.meets_min_resolution(800, 600));
        // Standardquelle ohne Filter lässt alles durch.
        assert!(webdav_source().meets_min_resolution(1, 1));
    }

    // ── Smart-Home-Ansicht (FA-46) ───────────────────────────────────────────

    #[test]
    fn alte_konfiguration_ohne_smart_home_laedt_mit_voreinstellung_fa_46() {
        // Eine config.json von vor FA-46 kennt den Block nicht. Ohne `default`
        // schluege das Laden fehl, und der Rahmen startete mit Standardwerten
        // statt mit den eigenen (NF-10).
        let c: AppConfig = serde_json::from_str(r#"{"intervalSeconds": 45}"#).unwrap();
        assert_eq!(c.interval_seconds, 45);
        assert_eq!(c.smart_home, SmartHomeConfig::default());
        assert!(
            !c.smart_home.is_enabled(),
            "ohne Adresse bleibt alles wie bisher"
        );
    }

    #[test]
    fn smart_home_voreinstellungen_e_74_e_76() {
        let d = SmartHomeConfig::default();
        assert_eq!(d.url, "");
        assert_eq!(d.timeout_seconds, 120);
        assert!(d.show_back_button, "Knopf ist voreingestellt an");
        // Oben rechts, weil die Seitenleiste des Dashboards links liegt.
        assert_eq!(d.back_button_corner, ButtonCorner::TopRight);
    }

    #[test]
    fn smart_home_block_darf_unvollstaendig_sein() {
        // Von Hand bearbeitet oder aus einer REST-Antwort zusammengesetzt:
        // fehlende Felder bekommen ihre Voreinstellung.
        let c: AppConfig = serde_json::from_str(
            r#"{"smartHome": {"url": "http://homeassistant.local:8123/wandtablet/jetzt?kiosk"}}"#,
        )
        .unwrap();
        assert_eq!(
            c.smart_home.url,
            "http://homeassistant.local:8123/wandtablet/jetzt?kiosk"
        );
        assert_eq!(c.smart_home.timeout_seconds, 120);
        assert!(c.smart_home.show_back_button);
    }

    #[test]
    fn smart_home_reist_in_camel_case() {
        // Das Frontend liest `smartHome.backButtonCorner` — ein anders
        // geschriebenes Feld kaeme dort als `undefined` an, ohne Fehler.
        let mut c = AppConfig::default();
        c.smart_home.back_button_corner = ButtonCorner::BottomLeft;
        let json = serde_json::to_value(&c).unwrap();
        let sh = &json["smartHome"];
        assert_eq!(sh["url"], "");
        assert_eq!(sh["timeoutSeconds"], 120);
        assert_eq!(sh["showBackButton"], true);
        assert_eq!(sh["backButtonCorner"], "bottomLeft");
    }

    #[test]
    fn smart_home_clamp_weist_fremde_schemata_ab_fa_46() {
        let mut c = AppConfig::default();
        for bad in [
            "javascript:alert(1)",
            "file:///data/data/dev.kerker.slowshow/config.json",
            "intent://scan/#Intent;scheme=zxing;end",
            "homeassistant.local:8123",
            "ftp://nas.local/",
        ] {
            c.smart_home.url = bad.into();
            c.clamp();
            assert_eq!(c.smart_home.url, "", "{bad} haette geleert werden muessen");
        }

        c.smart_home.url = "  https://ha.example.org/lovelace/0?kiosk  ".into();
        c.clamp();
        assert_eq!(c.smart_home.url, "https://ha.example.org/lovelace/0?kiosk");
    }

    #[test]
    fn smart_home_clamp_begrenzt_den_timeout_e_76() {
        let mut c = AppConfig::default();
        c.smart_home.timeout_seconds = 1;
        c.clamp();
        assert_eq!(c.smart_home.timeout_seconds, 30);

        c.smart_home.timeout_seconds = 86_400;
        c.clamp();
        assert_eq!(c.smart_home.timeout_seconds, 1800);

        c.smart_home.timeout_seconds = 300;
        c.clamp();
        assert_eq!(
            c.smart_home.timeout_seconds, 300,
            "Werte in der Spanne bleiben"
        );
    }

    #[test]
    fn quelle_video_einstellung_ueberschreibt_globalen_standard_e_88() {
        let mut s = webdav_source();
        // Global aus -> Master-Schalter sperrt alle Quellen.
        assert!(!s.includes_videos(false));
        assert!(s.includes_videos(true));

        s.include_videos = Some(true);
        assert!(!s.includes_videos(false));
        assert!(s.includes_videos(true));

        s.include_videos = Some(false);
        assert!(!s.includes_videos(false));
        assert!(!s.includes_videos(true));
    }

    #[test]
    fn overlay_layout_defaults_und_kollisionsschutz_e_90() {
        let mut c = AppConfig::default();
        assert_eq!(c.overlays.clock_zone, OverlayZone::BottomLeft);
        assert_eq!(c.overlays.caption_zone, OverlayZone::BottomRight);
        assert_eq!(c.overlays.clock_scale, OverlayScale::Medium);
        assert_eq!(c.overlays.caption_scale, OverlayScale::Medium);

        c.overlays.clock_zone = OverlayZone::TopRight;
        c.overlays.caption_zone = OverlayZone::TopRight;
        c.clamp();
        assert_ne!(c.overlays.clock_zone, c.overlays.caption_zone);

        let json = serde_json::to_string(&c.overlays).unwrap();
        assert!(json.contains(r#""clockZone":"topRight""#), "{json}");
        assert!(json.contains(r#""clockScale":"medium""#), "{json}");
    }
}
