/**
 * Typisierte Hülle um die Tauri-Kommandos.
 *
 * Einziger Ort im Frontend, an dem `invoke` vorkommt. Das hält die Grenze zum
 * Backend an einer Stelle nachvollziehbar und erleichtert das Nachziehen, wenn
 * sich `src-tauri/src/commands.rs` ändert.
 */

import { invoke, convertFileSrc } from '@tauri-apps/api/core'
import { EVENTS } from './types'
import type {
  Album,
  AppConfig,
  CacheEntry,
  CacheStats,
  CacheStorageStatus,
  DisplayState,
  FilterFacets,
  ImageFilter,
  ImagePage,
  LiveFrame,
  MqttStatus,
  Slide,
  Source,
  SubfolderEntry,
  SyncReport,
  PlaybackStats,
  FetchLogEntry,
  ResyncProgress,
  StorageBreakdown,
  DatabaseCheck,
} from './types'

/**
 * URL eines Bildes aus dem Cache.
 *
 * Bilder laufen ausschließlich über dieses Protokoll — nie über IPC. Ein
 * 5-MB-Foto als JSON-Array durch die Brücke zu schieben würde den
 * WebView-Speicher sprengen (R-03, NF-13).
 */
export function imageUrl(id: string, rev?: number): string {
  const base = convertFileSrc(id, 'slowshow')
  return rev && rev > 0 ? `${base}?r=${rev}` : base
}

/**
 * URL eines Bildes auf der Bühne — beim Livebild eines Kamerastroms (E-67)
 * die des neuesten Einzelbilds.
 *
 * Die Id bleibt über den ganzen Strom dieselbe; das Backend liefert unter ihr
 * stets das neueste Bild. Die Nummer als Anfrageparameter macht die URL je
 * Einzelbild neu, sonst lüde die WebView nichts nach. Das Asset-Protokoll
 * liest nur den Pfad. Das alte Bild bleibt stehen, bis das neue geladen ist
 * (HTML: „pending request") — kein Flackern, kein Vorladen nötig.
 */
export function stageUrl(
  id: string,
  live: LiveFrame | null | undefined,
  rev?: number,
): string {
  if (live && live.id === id) return `${imageUrl(id)}?f=${live.frame}`
  return imageUrl(id, rev)
}

/**
 * Präfix, an dem das Rust-Backend ein Vorschaubild erkennt (E-25).
 *
 * Muss mit `THUMB_PREFIX` in `src-tauri/src/lib.rs` übereinstimmen — die
 * Grenze prüft kein Compiler, deshalb steht sie in `api.test.ts`.
 */
export const THUMB_PREFIX = 't_'

/**
 * URL des Vorschaubilds (E-25).
 *
 * Ein Präfix statt eines eigenen Pfadsegments: `convertFileSrc` steckt die Id
 * per `encodeURIComponent` in *ein* Segment, aus `thumb/<id>` würde also
 * `thumb%2F<id>`. Buchstabe und Unterstrich überstehen die Kodierung
 * unverändert.
 */
export function thumbUrl(id: string, rev?: number): string {
  const base = convertFileSrc(THUMB_PREFIX + id, 'slowshow')
  return rev && rev > 0 ? `${base}?r=${rev}` : base
}

// ── Konfiguration ────────────────────────────────────────────────────────────

/** Ein Ausschnitt des Cache-Index für den Bild-Browser (E-25). */
export const imagePage = (
  offset: number,
  limit: number,
  filter: ImageFilter,
): Promise<ImagePage> => invoke('image_page', { offset, limit, filter })

/**
 * Meldet dem Backend, wie der Rahmen gerade hängt (E-26).
 *
 * Nötig nur bei `orientation: 'auto'` — dann weiß allein die Oberfläche, was
 * der Lagesensor ergeben hat. Wirkt sich ausschließlich auf die Paarbildung
 * aus (FA-08).
 */
export const setFrameOrientation = (portrait: boolean): Promise<void> =>
  invoke('set_frame_orientation', { portrait })

/**
 * Setzt die eingestellte Ausrichtung am Fenster durch (E-26).
 *
 * Muss vom Frontend kommen: Tauris `setup()` läuft auf einem eigenen Thread und
 * kann die JNI-Brücke noch nicht erreichen. Steht die WebView, steht sie.
 */
export const applyOrientation = (): Promise<void> => invoke('apply_orientation')

/**
 * Meldet dem Backend die Displaygröße in echten Pixeln (NF-12, R-03).
 *
 * `screen` liefert CSS-Pixel; erst mal `devicePixelRatio` ergibt die
 * Auflösung, in der das Bild wirklich landet. Das Backend deckelt damit die
 * Zielgröße beim Aufbereiten — ein Foto größer als der Schirm kostet die
 * WebView Speicher, den niemand sieht.
 *
 * Einmal beim Start: die Displaygröße ändert sich nicht, und die Ausrichtung
 * wandert ohnehin über `setFrameOrientation`.
 */
/**
 * Fassung der laufenden App.
 *
 * Aus dem Backend und nicht aus `package.json`: maßgeblich ist, was auf dem
 * Gerät installiert ist. Eine im Frontend eingetragene Zahl wäre eine vierte
 * Stelle, an der eine Versionsnummer steht — und die erste, die vergessen wird.
 */
export const appVersion = (): Promise<string> => invoke('app_version')

export function reportDisplaySize(): Promise<void> {
  const ratio = window.devicePixelRatio || 1
  return invoke('set_display_size', {
    width: Math.round(window.screen.width * ratio),
    height: Math.round(window.screen.height * ratio),
  })
}

/**
 * Gibt ein Foto aus der Quarantäne frei (F4, E-31).
 *
 * `trustSender` nimmt den Absender dauerhaft in die Freigabeliste und holt
 * alle seine wartenden Fotos mit. Liefert die Anzahl freigegebener Bilder.
 */
export const releaseQuarantine = (id: string, trustSender: boolean): Promise<number> =>
  invoke('release_quarantine', { id, trustSender })

/** Jahre und Absender mit Anzahl, für die Filterauswahl (F5). */
export const filterFacets = (): Promise<FilterFacets> => invoke('filter_facets')

/** Wie viele Fotos auf Freigabe warten — Grundlage des Hinweises (E-31). */
export const quarantineCount = (): Promise<number> => invoke('quarantine_count')

export const getConfig = (): Promise<AppConfig> => invoke('get_config')

export const setConfig = (config: AppConfig): Promise<AppConfig> =>
  invoke('set_config', { config })

export const exportConfig = (): Promise<string> => invoke('export_config')

export const importConfig = (json: string): Promise<AppConfig> =>
  invoke('import_config', { json })

// ── Anzeige ──────────────────────────────────────────────────────────────────

export const getDisplayState = (): Promise<DisplayState> => invoke('get_display_state')

export const currentSlide = (): Promise<Slide | null> => invoke('current_slide')

/**
 * Naechstes Bild. `manual` unterscheidet Wisch- und Tippgeste vom Taktgeber:
 * nur eine Geste beendet ein Fremdbild aus Home Assistant (E-52), der Takt
 * laesst es haengen.
 */
export const nextSlide = (manual = false): Promise<Slide | null> => invoke('next_slide', { manual })

export const prevSlide = (manual = false): Promise<Slide | null> => invoke('prev_slide', { manual })

export const setPlaying = (playing: boolean): Promise<void> =>
  invoke('set_playing', { playing })

export const isPlaying = (): Promise<boolean> => invoke('is_playing')

/**
 * Öffnet die Smart-Home-Ansicht (FA-46, E-73).
 *
 * `true`, wenn sie offen ist. `false` ohne Adresse, außerhalb der Aktivzeit
 * (E-79) und auf dem Desktop — dann bleibt der Tipp eine Pause. Ob geöffnet
 * wird, entscheidet das Backend (`smart_home::plan_open`).
 *
 * @param label Aufschrift des Zurück-Knopfs in der Sprache der Oberfläche
 */
export const openSmartHome = (label: string): Promise<boolean> =>
  invoke('open_smart_home', { label })

/** Die als Nächstes anzuzeigenden Bild-Ids (FA-31). */
export const prefetchWindow = (): Promise<string[]> => invoke('prefetch_window')

/** Metadaten für die Einblendungen (FA-07). */
export const imageInfo = (id: string): Promise<CacheEntry | null> =>
  invoke('image_info', { id })

// ── Ausschlussliste (FA-30) ──────────────────────────────────────────────────

export const excludeImage = (id: string): Promise<void> => invoke('exclude_image', { id })

export const includeImage = (id: string): Promise<void> => invoke('include_image', { id })

/** Dreht ein gecachtes Foto um 90° im Uhrzeigersinn (E-94). */
export const rotateImage = (id: string): Promise<CacheEntry> => invoke('rotate_image', { id })


// ── Cache und Quellen ────────────────────────────────────────────────────────

export const cacheStats = (): Promise<CacheStats> => invoke('cache_stats')

/** Aktueller Speicherort und verfügbare Datenträger für den Bild-Cache (E-99). */
export const cacheStorageStatus = (): Promise<CacheStorageStatus> =>
  invoke('cache_storage_status')

/** Zieht den Bild-Cache auf einen anderen Datenträger um (E-99). */
export const moveCacheStorage = (volumeId: string): Promise<CacheStorageStatus> =>
  invoke('move_cache_storage', { volumeId })

/** Bricht einen laufenden Cache-Umzug ab (E-99). */
export const cancelCacheMove = (): Promise<void> => invoke('cancel_cache_move')

/** Wechselt bei fehlender SD-Karte zurück auf den internen Speicher (E-99). */
export const switchMissingSdToDevice = (): Promise<CacheStorageStatus> =>
  invoke('switch_missing_sd_to_device')

export const sourceCounts = (): Promise<Record<string, number>> => invoke('source_counts')
export const sourceVideoCounts = (): Promise<Record<string, number>> =>
  invoke('source_video_counts')
export const nearbyPhotos = (id: string): Promise<CacheEntry[]> =>
  invoke('nearby_photos', { id })

let cachedMediaPort = 0

/** Fragt den lokalen Loopback-Port für Videostreaming ab (E-88). */
export async function initMediaServer(): Promise<number> {
  if (cachedMediaPort > 0) return cachedMediaPort
  try {
    const port = await invoke<number>('media_server_port')
    if (typeof port === 'number' && port > 0) cachedMediaPort = port
  } catch {
    // Im Test-/Mock-Betrieb greift der Fallback auf imageUrl().
  }
  return cachedMediaPort
}

/** URL für Videoclips: nutzt echtes HTTP/1.1 auf 127.0.0.1 (Range-Streaming). */
export function videoUrl(id: string): string {
  if (cachedMediaPort > 0) {
    return `http://127.0.0.1:${cachedMediaPort}/media/${encodeURIComponent(id)}`
  }
  return imageUrl(id)
}

export const addSource = (source: Source, password?: string): Promise<AppConfig> =>
  invoke('add_source', { source, password: password ?? null })

export const updateSource = (source: Source, password?: string): Promise<AppConfig> =>
  invoke('update_source', { source, password: password ?? null })

export const removeSource = (id: string): Promise<AppConfig> => invoke('remove_source', { id })

/**
 * Prüft eine Quelle. Bei einem Postfach kommt die Zahl der ungelesenen
 * Nachrichten zurück, sonst `null` — die Zahl belegt beim Einrichten, dass
 * auch der richtige Ordner gewählt ist.
 */
export const testSource = (source: Source, password: string): Promise<number | null> =>
  invoke('test_source', { source, password })

/**
 * Die Unterordner eines Ordners der Quelle, eine Ebene (E-70). `path` ist
 * relativ zum gewählten Ordner, `''` für ihn selbst. Nimmt den Entwurf aus
 * dem Dialog; ein leeres Passwort heißt „das gespeicherte".
 */
export const listSubfolders = (
  source: Source,
  password: string,
  path: string,
): Promise<SubfolderEntry[]> => invoke('list_subfolders', { source, password, path })

/**
 * Gleicht ein Postfach vollständig neu ab (Wartung F8).
 *
 * Läuft in Stapeln à 50 mit Pause dazwischen, damit die Diashow weiterläuft.
 * Vorhandene Fotos bleiben unangetastet. Liefert die Zahl der neu abgelegten.
 */
export const resyncMailbox = (sourceId: string): Promise<number> =>
  invoke('resync_mailbox', { sourceId })

/**
 * Hört auf den Fortschritt eines Neuabgleichs (Wartung F8).
 *
 * Der Aufruf von `resyncMailbox` läuft minutenlang und könnte am Ende nur
 * „fertig" oder „fehlgeschlagen" melden. Der Zwischenstand kommt deshalb als
 * Ereignis. Gibt die Abmeldefunktion zurück.
 */
export const onResyncProgress = async (
  handler: (p: ResyncProgress) => void,
): Promise<() => void> => {
  const { listen } = await import('@tauri-apps/api/event')
  return listen<ResyncProgress>(EVENTS.resync, (e) => handler(e.payload))
}

/** Bricht einen laufenden Neuabgleich ab (Wartung F8). */
export const cancelResync = (): Promise<void> => invoke('cancel_resync')

/** Belegung nach Jahr und Absender (Wartung F9). */
export const storageBreakdown = (): Promise<StorageBreakdown> => invoke('storage_breakdown')

/** Vergleicht Index und Dateibestand. Ändert nichts (Wartung F10). */
export const checkDatabase = (): Promise<DatabaseCheck> => invoke('check_database')

/**
 * Räumt auf, was die Prüfung findet (Wartung F10).
 *
 * Prüft im Backend erneut, statt dem angezeigten Ergebnis zu vertrauen —
 * dazwischen kann ein Sync gelaufen sein. Liefert die freigewordenen Bytes.
 */
export const repairDatabase = (): Promise<number> => invoke('repair_database')

/**
 * Baut den anonymisierten Diagnosebericht (Wartung F11).
 *
 * Enthält keine Mailadressen, Servernamen, Quellennamen oder Dateinamen;
 * Absender erscheinen als „Absender A". Serverfehler sind auf die erste Zeile
 * und 200 Zeichen gekürzt.
 */
export const diagnosticReport = (
  androidRelease: string,
  deviceModel: string,
): Promise<string> => invoke('diagnostic_report', { androidRelease, deviceModel })

/** Die letzten Postfach-Abrufe, neueste zuerst (Wartung F6). */
export const fetchLog = (): Promise<FetchLogEntry[]> => invoke('fetch_log')

/**
 * Stand des letzten Abrufs einer Quelle (Wartung F5).
 *
 * `null`, solange noch nie abgerufen wurde.
 */
export const lastFetch = (sourceId: string): Promise<FetchLogEntry | null> =>
  invoke('last_fetch', { sourceId })

/** Statistik der Zufallswiedergabe (Wartung F1). */
export const playbackStats = (): Promise<PlaybackStats> => invoke('playback_stats')

/**
 * Beginnt den Durchlauf von vorn (Wartung F2).
 *
 * Nicht destruktiv: nur die Urne wird geleert. Anzeigezähler und Zeitpunkte
 * bleiben — dafür gibt es `resetHistory`.
 */
export const restartCycle = (): Promise<void> => invoke('restart_cycle')

/**
 * Setzt Anzeigezeitpunkt und -zähler des aktuellen Bestands zurück (F3).
 *
 * Liefert die Zahl der geänderten Einträge. Destruktiv — die Oberfläche fragt
 * vorher nach.
 */
export const resetHistory = (): Promise<number> => invoke('reset_history')

/** Ein freigegebener Absender samt Zahl seiner Fotos (F4, E-32). */
export interface AllowedSender {
  address: string
  photoCount: number
}

export const allowedSenders = (sourceId: string): Promise<AllowedSender[]> =>
  invoke('allowed_senders', { sourceId })

/**
 * Nimmt einen Absender von der Freigabeliste.
 *
 * `requarantine` entscheidet über die vorhandenen Fotos: nur künftige Mails
 * wieder prüfen, oder auch die alten Bilder erneut warten lassen (E-32).
 * Liefert die Zahl der Fotos, die zurück in die Quarantäne gegangen sind.
 */
export const removeAllowedSender = (
  sourceId: string,
  sender: string,
  requarantine: boolean,
): Promise<number> => invoke('remove_allowed_sender', { sourceId, sender, requarantine })

export const listNextcloudAlbums = (
  url: string,
  username: string,
  password: string,
  allowInsecureTls: boolean,
): Promise<Album[]> =>
  invoke('list_nextcloud_albums', { url, username, password, allowInsecureTls })

// ── MQTT (FA-55) ─────────────────────────────────────────────────────────────

/** Legt das Broker-Passwort verschlüsselt ab. Leer entfernt es. */
export const setMqttPassword = (password: string): Promise<void> =>
  invoke('set_mqtt_password', { password })

export const hasMqttPassword = (): Promise<boolean> => invoke('has_mqtt_password')

export const mqttStatus = (): Promise<MqttStatus> => invoke('mqtt_status')

/** Verbindet neu — nach einer korrigierten Adresse. */
export const mqttReconnect = (): Promise<MqttStatus> => invoke('mqtt_reconnect')

// ── Synchronisierung ─────────────────────────────────────────────────────────

export const syncNow = (sourceId?: string): Promise<SyncReport[]> =>
  invoke('sync_now', { sourceId: sourceId ?? null })

/** Setzt Delta-Markierungen für Bilder ohne GPS zurück und stößt Sync an (E-89). */
export const rescanMetadata = (): Promise<number> => invoke('rescan_metadata')

/** Öffnet eine `geo:`-URI in einer installierten Karten-App auf Android (E-100). */
export const openGeoUri = (uri: string): Promise<boolean> => invoke('open_geo_uri', { uri })
