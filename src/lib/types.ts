/**
 * Spiegelbild des Rust-Datenmodells (`src-tauri/src/model.rs`).
 *
 * Wird eine Struktur dort geändert, muss sie hier nachgezogen werden — der
 * Compiler kann diese Grenze nicht prüfen. Die Tests in `types.test.ts` decken
 * deshalb die Standardwerte ab, die beide Seiten teilen.
 */

/** Reihenfolge der Diashow (FA-03, fortgeschrieben durch E-29). */
export type PlayOrder = 'smart' | 'random' | 'fileName' | 'chronological'

/** Zeitraum der Diashow-Auswahl (F5). */
export type TimeFilter =
  | { type: 'all' }
  | { type: 'last12Months' }
  | { type: 'thisYear' }
  | { type: 'years'; years: number[] }

/** Welche Bilder in die Diashow kommen (F5). */
export interface PlaybackFilter {
  time: TimeFilter
  /** Nur diese Absender. Leer = alle. */
  senders: string[]
  /** Bilder ohne Aufnahmedatum mitzeigen. */
  includeUndated: boolean
}

/** Jahre und Absender mit Anzahl, für die Filterauswahl (F5). */
export interface FilterFacets {
  /** `[Jahr, Anzahl]`, neueste zuerst. */
  years: [number, number][]
  /** `[Absender, Anzahl]`, häufigste zuerst. */
  senders: [string, number][]
  undated: number
}

/** Feineinstellungen der Wiedergabe (E-29). */
export interface PlaybackConfig {
  newBoost: boolean
  leastRecentlyShown: boolean
  clusterFilter: boolean
  /** Nur bei `chronological`: neueste zuerst. */
  newestFirst: boolean
}

/** Darstellung bei abweichendem Seitenverhältnis (FA-05). */
export type FitMode = 'contain' | 'cover'

/** Umgang mit Hochkant- und Extremformaten bei „Ausfüllen“ (E-93). */
export type PortraitMode = 'pair' | 'blur' | 'fill'

/** Ausrichtung des Rahmens (E-26). Gegenstück zu `model::Orientation`. */
export type Orientation = 'landscape' | 'portrait' | 'auto'

/** Ziffern oder Zeiger (E-20). Gegenstück zu `model::ClockStyle`. */
export type ClockStyle = 'digital' | 'analog'

export interface TransitionConfig {
  /** Weiche Überblendungen (FA-06). */
  enabled: boolean
  durationMs: number
}

/** Einblendungen, einzeln schaltbar (FA-07). */
/** Sichtbarkeit einer Diashow-Einblendung (FA-07, E-87). */
export type OverlayVisibility = 'off' | 'onTap' | 'on'

/** Ist ein Overlay bei aktuellem `revealed`-Zustand sichtbar (E-87)? */
export function isOverlayVisible(
  mode: OverlayVisibility | boolean | undefined,
  revealed: boolean,
): boolean {
  if (mode === 'on' || mode === true) return true
  if (mode === 'onTap') return revealed
  return false
}

export interface OverlayConfig {
  showClock: OverlayVisibility
  showDate: OverlayVisibility
  showFileName: OverlayVisibility
  showTakenAt: OverlayVisibility
  /** Direkter Elternordner des Fotos, Fallback Quellenname (E-87). */
  showFolderName: OverlayVisibility
  /** Aufnahmeort aus EXIF-GPS per Offline-Geocoding (E-89). */
  showLocation?: OverlayVisibility
  /** Einbrennschutz durch periodisches Verschieben (NF-07). */
  pixelShift: boolean
  /** Zahnrad oben rechts — kurzer Weg in die Einstellungen (FA-40). */
  showSettingsButton: OverlayVisibility
  /** Durchgestrichenes Auge — Bild aus der Diashow nehmen (FA-30). */
  showExcludeButton: OverlayVisibility
  /** Drehen-Knopf — Foto um 90° im Uhrzeigersinn drehen (E-94). */
  showRotateButton?: OverlayVisibility
  /** Video-Steuerung oben mittig (Play/Pause, Replay, Ton, Zeit, E-96, E-104). */
  showVideoControls?: OverlayVisibility
  /** Hinweis, wenn Fotos auf Freigabe warten (F4, E-31). */
  showQuarantineHint: boolean
  /** Ziffern oder Zeiger für die Uhr über dem Foto (E-20). */
  clockStyle: ClockStyle
  /** Position der Gruppe „Uhr & Datum“ (E-90). */
  clockZone?: OverlayZone
  /** Position der Gruppe „Bildinfos“ (E-90). */
  captionZone?: OverlayZone
  /** Größenstufe der Gruppe „Uhr & Datum“ (E-90). */
  clockScale?: OverlayScale
  /** Größenstufe der Gruppe „Bildinfos“ (E-90). */
  captionScale?: OverlayScale
  /** Zeitfenster für den Moment-Streifen (E-91). */
  momentWindow?: MomentWindow
  /** Maximale Anzahl Bilder im Moment-Streifen (E-91: 10 / 30 / 50). */
  momentLimit?: number
}

/** Zeitfenster für den Moment-Streifen rund um das aktuelle Foto (E-91). */
export type MomentWindow = 'min15' | 'hour1' | 'hour6' | 'sameDay'

/** Einrastzone für Overlay-Gruppen (E-90). */
export type OverlayZone =
  | 'topLeft'
  | 'topCenter'
  | 'topRight'
  | 'bottomLeft'
  | 'bottomCenter'
  | 'bottomRight'

/** Größenstufe für Overlay-Gruppen (E-90: 80 % / 100 % / 130 %). */
export type OverlayScale = 'small' | 'medium' | 'large'

/** Aktivzeiten und Nachtmodus (FA-52, FA-54). */
export interface ScheduleConfig {
  enabled: boolean
  activeFrom: string
  activeTo: string
  nightClock: boolean
  /** Ziffern oder Zeiger für die Nachtuhr (E-20). */
  nightClockStyle: ClockStyle
}

/** Helligkeitssteuerung (FA-53). */
export interface BrightnessConfig {
  level: number
  autoDim: boolean
  dimFrom: string
  dimLevel: number
  /** Das Gerät regelt die Helligkeit selbst (E-22). */
  deviceControlled: boolean
}

/**
 * `DisplayState.brightness`, wenn die App die Helligkeit nicht regelt (E-22).
 * Gegenstück zu `schedule::DEVICE_CONTROLLED`.
 */
export const DEVICE_CONTROLLED_BRIGHTNESS = 0

/** Cache-Ringpuffer und Prefetch (FA-27, FA-31, NF-12). */
export interface CacheConfig {
  maxBytes: number
  prefetchCount: number
  targetWidth: number
  targetHeight: number
  jpegQuality: number
}

/** Heimnetz-Steuerung (FA-55). */
export interface RemoteConfig {
  enabled: boolean
  port: number
  token: string
}

/** Der Rahmen als DLNA-Medienrenderer — von Home Assistant ohne Eingabe gefunden (E-47). */
export interface UpnpConfig {
  enabled: boolean
  port: number
  /** Eindeutige Kennung, vom Backend erzeugt und behalten. */
  udn: string
  friendlyName: string
}

/** MQTT-Anbindung an Home Assistant (FA-55). */
export interface MqttConfig {
  enabled: boolean
  host: string
  port: number
  username: string
  /** Wurzel aller Topics. Bei mehreren Rahmen je Gerät ein eigener. */
  baseTopic: string
  /** Entitäten in Home Assistant selbst anmelden. */
  discovery: boolean
  discoveryPrefix: string
}

/**
 * Ecke des Zurück-Knopfs über der Smart-Home-Ansicht (FA-46, E-74).
 * Gegenstück zu `model::ButtonCorner`.
 */
export type ButtonCorner = 'topLeft' | 'topRight' | 'bottomLeft' | 'bottomRight'

/** Smart-Home-Ansicht hinter dem Tipp in die Mitte (FA-46). Gegenstück zu `model::SmartHomeConfig`. */
export interface SmartHomeConfig {
  /** Adresse der Oberfläche, nur http und https. Leer heißt aus. */
  url: string
  /** Rückkehr zur Diashow nach so vielen Sekunden ohne Berührung (E-74, E-76). */
  timeoutSeconds: number
  /** Kleiner Knopf „Diashow“ über der Seite (E-74). */
  showBackButton: boolean
  backButtonCorner: ButtonCorner
}

/** Zustand der MQTT-Verbindung (Gegenstück zu mqtt::MqttStatus). */
export interface MqttStatus {
  /** Ist der Dienst gestartet? */
  running: boolean
  /** Steht die Verbindung zum Broker wirklich? */
  connected: boolean
  /** Letzter Fehler, solange keine Verbindung steht. */
  lastError: string | null
}

export type SourceKind =
  | { type: 'local'; safUri: string; displayPath: string }
  | {
      type: 'webDav'
      url: string
      username: string
      passwordRef: string
      allowInsecureTls: boolean
    }
  | {
      type: 'nextcloud'
      url: string
      username: string
      passwordRef: string
      album: string
      usePreviewApi: boolean
      allowInsecureTls: boolean
    }
  | {
      /** Postfach, aus dem Fotos per Mail eintreffen (E-30). */
      type: 'mail'
      host: string
      port: number
      username: string
      passwordRef: string
      folder: string
      /** Absender, deren Fotos ohne Quarantäne durchgehen (F4). */
      allowedSenders: string[]
      /** Auch bereits gelesene Nachrichten holen (E-34). */
      includeSeen: boolean
      /** Auch bekannte Absender erst in Quarantäne legen. */
      quarantineAll: boolean
      maxAttachmentBytes: number
      maxMailsPerHour: number
      quality: MailQuality
    }

/** Ablagequalität für Mail-Fotos (E-30). */
export type MailQuality = 'frugal' | 'standard' | 'original'

export interface Source {
  id: string
  name: string
  kind: SourceKind
  /** Fließt die Quelle in die Diashow ein? (FA-25) */
  enabled: boolean
  /** Ausdrücklich angeschaltete Unterordner (FA-29, E-70). */
  subfolders: string[]
  /** Ausdrücklich abgeschaltete Unterordner (E-70). */
  excludedSubfolders: string[]
  /**
   * Bilder direkt im gewählten Ordner (E-70). `null` nur bei Quellen von vor
   * E-70; die Auflösung steht in `selectionOf` (src/lib/subfolders.ts).
   */
  includeRoot: boolean | null
  /** Neue Unterordner automatisch aufnehmen (E-70). `null` wie oben. */
  includeNewSubfolders: boolean | null
  /** Videos aus dieser Quelle einbeziehen (E-88). `null`/fehlend = globaler Standard. */
  includeVideos?: boolean | null
  minWidth: number
  minHeight: number
  syncIntervalMinutes: number
  lastSync: number | null
}

export interface AppConfig {
  intervalSeconds: number
  order: PlayOrder
  fitMode: FitMode
  transition: TransitionConfig
  overlays: OverlayConfig
  schedule: ScheduleConfig
  brightness: BrightnessConfig
  cache: CacheConfig
  remote: RemoteConfig
  mqtt: MqttConfig
  upnp: UpnpConfig
  /** Smart-Home-Ansicht (FA-46). */
  smartHome: SmartHomeConfig
  /** Zwei Hochformatbilder nebeneinander (FA-08). */
  pairMode: boolean
  /** Umgang mit Hochkant- und Extremformaten bei „Ausfüllen“ (E-93). */
  portraitMode?: PortraitMode
  /** Langsames Zoomen/Schwenken (FA-10). */
  kenBurns: boolean
  /** Intelligenter Bildausschnitt via Gesichtserkennung & Saliency (E-92). */
  smartCrop: boolean
  /** Videoclips (MP4, MOV, WebM) in der Diashow einbeziehen (FA-11, E-88). */
  includeVideos: boolean
  /** Videos automatisch abspielen oder als Standbild im Foto-Intervall zeigen (E-104). */
  videoAutoplay?: boolean
  /** Maximale Videogröße in Bytes (E-88, Standard 50 MB). */
  maxVideoBytes: number
  /** Altlast, ohne Wirkung seit E-80 — nur zur Abwärtskompatibilität im Schema. */
  protectSettings: boolean
  /** Ausrichtung des Rahmens (E-26). */
  orientation: Orientation
  /** Feineinstellungen der Wiedergabe (E-29). */
  playback: PlaybackConfig
  /** Auswahl, welche Bilder laufen (F5). */
  filter: PlaybackFilter
  language: 'auto' | 'de' | 'en'
  sources: Source[]
}

/** Was gerade auf dem Schirm steht. */
export type Slide =
  | { kind: 'single'; id: string }
  | { kind: 'pair'; left: string; right: string }

/** Metadaten eines zwischengespeicherten Bildes. */
/** Art eines Cache-Eintrags (E-88). */
export type MediaKind = 'image' | 'video'

export interface CacheEntry {
  id: string
  sourceId: string
  relPath: string
  fileName: string
  mediaKind?: MediaKind
  mimeType?: string | null
  etag: string | null
  remoteSize: number | null
  remoteMtime: number | null
  /** EXIF-Aufnahmedatum als Unix-Zeitstempel (FA-07). */
  takenAt: number | null
  /** EXIF-GPS-Koordinaten & offline aufgelöster Ort (E-89). */
  latitude?: number | null
  longitude?: number | null
  locationCity?: string | null
  locationCountry?: string | null
  /** Normierter Fokuspunkt 0.0..=1.0 fuer Smart Crop & Ken Burns (E-92). */
  focalX?: number | null
  focalY?: number | null
  width: number
  height: number
  /** Manuelle Drehung im Uhrzeigersinn in Grad: 0, 90, 180 oder 270 (E-94). */
  rotationDeg?: number
  bytes: number
  addedAt: number
  lastShown: number | null
  excluded: boolean
  /** Größe des Vorschaubilds, sobald eines erzeugt wurde (E-25). */
  thumbBytes: number | null
  /** Wie oft das Bild bereits gezeigt wurde (E-29). */
  showCount: number
  /** Herkunft, falls das Bild per Mail kam (E-30). */
  mail: MailMeta | null
}

/** Was der Bild-Browser anzeigt (E-25, erweitert durch E-31). */
export type ImageFilter =
  | 'all'
  | 'excluded'
  | 'included'
  | 'quarantine'
  /** Noch nie in der Diashow gewesen (Wartung F4). */
  | 'neverShown'

/** Wodurch ein Abruf ausgelöst wurde (Wartung F6). */
export type FetchTrigger = 'interval' | 'manual' | 'resync'

/** Fortschritt eines Postfach-Neuabgleichs (Wartung F8). */
/** Belegung einer Gruppe — Jahr oder Absender (Wartung F9). */
export interface StorageGroup {
  label: string
  count: number
  bytes: number
}

/** Aufschlüsselung des Speichers (Wartung F9). */
export interface StorageBreakdown {
  byYear: StorageGroup[]
  bySender: StorageGroup[]
}

/** Ergebnis der Datenbank-Prüfung (Wartung F10). */
export interface DatabaseCheck {
  /** Einträge im Index, zu denen keine Datei existiert. */
  missingFiles: string[]
  /** Dateien ohne Eintrag. */
  orphanFiles: string[]
  orphanThumbs: string[]
  reclaimableBytes: number
}

export interface ResyncProgress {
  done: number
  total: number
  added: number
}

/** Ein Eintrag im Abruf-Protokoll (Wartung F6). */
export interface FetchLogEntry {
  at: number
  sourceId: string
  trigger: FetchTrigger
  /** Nachrichten im Ordner zum Zeitpunkt des Laufs. */
  seenInFolder: number
  /** Davon bereits bekannt — Stufe eins des zweistufigen Abrufs (E-34). */
  alreadyKnown: number
  checked: number
  added: number
  quarantined: number
  skipped: number
  failed: number
  /** Klartext; `null` bei einem geglückten Lauf. */
  error: string | null
}

/** Ein Bild in einer der Bestenlisten der Statistik (Wartung F1). */
export interface TopEntry {
  id: string
  fileName: string
  showCount: number
  lastShown: number | null
}

/** Statistik der Zufallswiedergabe (Wartung F1). */
export interface PlaybackStats {
  /** Alle Bilder im Cache, auch ausgeblendete und wartende. */
  total: number
  /** Davon in der Diashow spielbar — Bezugsgröße des Durchlaufs. */
  eligible: number
  neverShown: number
  /** Im laufenden Durchlauf noch offen. */
  bagRemaining: number
  cycles: number
  mostShown: TopEntry[]
  longestUnseen: TopEntry[]
}

/** Herkunft eines per Mail eingetroffenen Fotos (E-30). */
export interface MailMeta {
  sender: string
  subject: string
  /** Hash der Message-ID. */
  messageId: string
  /** Wartet das Foto auf Freigabe? (F4) */
  quarantined: boolean
}

/** Ein Ausschnitt des Cache-Index für den Bild-Browser (E-25). */
export interface ImagePage {
  entries: CacheEntry[]
  /** Anzahl aller Einträge, die zum Filter passen. */
  total: number
}

export interface CacheStats {
  images: number
  bytes: number
  maxBytes: number
  excluded: number
  /** Belegung durch Vorschaubilder (E-25), getrennt ausgewiesen. */
  thumbBytes: number
  /** Bytes, die aus deaktivierten Quellen / ausgeschlossenen Bildern freigebbar sind (E-103). */
  reclaimableBytes?: number
}

/** Ein verfügbarer Datenträger für den Bild-Cache (E-99). */
export interface StorageVolume {
  id: string
  path: string
  removable: boolean
  ready: boolean
  label: string
  freeBytes: number
  totalBytes: number
}

/** Zustand des Cache-Speicherorts (E-99). */
export interface CacheStorageStatus {
  currentVolumeId: string
  missingSd: boolean
  moving: boolean
  cacheBytes: number
  volumes: StorageVolume[]
}

/** Fortschritt beim Umzug des Bild-Caches (E-99). */
export interface CacheMoveProgress {
  copiedBytes: number
  totalBytes: number
  copiedFiles: number
  totalFiles: number
}

/** Anzeigezustand aus dem Zeitplan (FA-52–54). */
export interface DisplayState {
  slideshowActive: boolean
  showNightClock: boolean
  brightness: number
}

/** Zwischenstand eines laufenden Syncs (Gegenstueck zu sync::SyncProgress). */
export interface SyncProgress {
  sourceId: string
  sourceName: string
  done: number
  total: number
  stored: number
  current: string
}

export interface SyncReport {
  sourceId: string
  added: number
  updated: number
  unchanged: number
  removed: number
  skipped: number
  failed: number
  evicted: number
  truncated: boolean
  error: string | null
  /** Grund des ersten Fehlschlags samt Schritt, etwa „Lesen: …". */
  firstFailure: string | null
  /** Angeschaltete Unterordner, die es an der Quelle nicht gibt (E-70). */
  missingSubfolders: string[]
  /** Sync wurde wegen erreichtem Cache-Limit angehalten (E-103). */
  cacheFull?: boolean
}

/** Ein Unterordner für die Auswahl im Quellendialog (E-70). */
export interface SubfolderEntry {
  name: string
  /** Relativ zum gewählten Ordner, mit `/` getrennt. */
  path: string
  /** Liegt eine `.nomedia` darin (bei WhatsApp: Sent, Private)? */
  nomedia: boolean
  /** Hat er selbst Unterordner? */
  hasChildren: boolean
}

export interface Album {
  name: string
}

/** Ereignisnamen aus `state::events`. */
export const EVENTS = {
  slide: 'slowshow://slide',
  sync: 'slowshow://sync',
  syncProgress: 'slowshow://sync-progress',
  /** Fortschritt eines Postfach-Neuabgleichs (Wartung F8). */
  resync: 'slowshow://resync',
  display: 'slowshow://display',
  config: 'slowshow://config',
  mqtt: 'slowshow://mqtt',
  /** Neues Einzelbild eines Kamerastroms (E-67). */
  liveFrame: 'slowshow://live-frame',
  /** Die Smart-Home-Ansicht ist zu, die Diashow läuft weiter (FA-46). */
  smartHomeClosed: 'slowshow://smart-home-closed',
  /** Fortschritt beim Umzug des Bild-Caches (E-99). */
  cacheMove: 'slowshow://cache-move',
} as const

/**
 * Nutzlast von `EVENTS.liveFrame` (E-67): nur Id und Nummer. Das Bild selbst
 * holt die Bühne über das Asset-Protokoll (`stageUrl`), nie über IPC.
 */
export interface LiveFrame {
  id: string
  frame: number
}

/** Alle Bild-Ids eines Slides — für Prefetch und Overlays. */
export function slideIds(slide: Slide | null): string[] {
  if (!slide) return []
  return slide.kind === 'single' ? [slide.id] : [slide.left, slide.right]
}
