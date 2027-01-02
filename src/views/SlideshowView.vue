<script setup lang="ts">
/**
 * Die Diashow — Hauptansicht der App (Artboards D1–D6).
 *
 * Vollbild, Endlosschleife, Bedienung ausschließlich über Gesten. Außerhalb der
 * Aktivzeit übernimmt der Nachtmodus (FA-52, FA-54). Ist eine
 * Smart-Home-Oberfläche eingetragen, öffnet der Tipp in die Mitte sie (FA-46).
 *
 * Immer dunkel, auch wenn das System hell eingestellt ist (E-64): das Foto
 * ist die einzige helle Fläche, und nachts bleibt der Schirm dunkel. Die
 * Klasse `ss-always-dark` an der Wurzel setzt dafür den dunklen Tokensatz.
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import SlideStage from '@/components/SlideStage.vue'
import ClockOverlay from '@/components/ClockOverlay.vue'
import CaptionOverlay from '@/components/CaptionOverlay.vue'
import LocationMapModal from '@/components/LocationMapModal.vue'
import MomentPreviewModal from '@/components/MomentPreviewModal.vue'
import MomentStrip from '@/components/MomentStrip.vue'
import NightClock from '@/components/NightClock.vue'
import SsButton from '@/components/SsButton.vue'
import { useConfigStore } from '@/stores/config'
import { useSlideshowStore } from '@/stores/slideshow'
import {
  createGestureRecognizer,
  IDENTITY_TRANSFORM,
  type StageTransform,
} from '@/composables/useGestures'
import { usePixelShift } from '@/composables/usePixelShift'
import * as api from '@/lib/api'
import { formatLocation, formatVideoTime } from '@/lib/format'
import { localeTag } from '@/lib/i18n'
import { retryUntilResolved } from '@/lib/retry'
import { EVENTS, isOverlayVisible, type CacheEntry, type PortraitMode } from '@/lib/types'
import { listen } from '@tauri-apps/api/event'

const router = useRouter()
const { t } = useI18n()
const config = useConfigStore()
const show = useSlideshowStore()

const toast = ref<string | null>(null)
let toastTimer: ReturnType<typeof setTimeout> | null = null

/** Dauer, für die „Bei Tipp“-Einblendungen nach einer Berührung sichtbar bleiben (E-87, E-91). */
const OVERLAY_REVEAL_MS = 8000
const overlaysRevealed = ref(false)
let overlaysWereOpenAtDown = false
let revealTimer: ReturnType<typeof setTimeout> | null = null

function revealOverlays() {
  if (!show.hasImages || !active.value) return
  overlaysRevealed.value = true
  if (revealTimer) clearTimeout(revealTimer)
  revealTimer = setTimeout(() => {
    if (momentOpen.value || momentPreviewIndex.value !== null) {
      revealOverlays()
      return
    }
    overlaysRevealed.value = false
  }, OVERLAY_REVEAL_MS)
}

/** Gibt es mindestens eine Einblendung im Modus „Bei Tipp“ oder Moment-Nachbarn (E-91)? */
const hasOnTapOverlays = computed(() => {
  const o = cfg.value?.overlays
  if (!o) return false
  const anyOnTap = [
    o.showClock,
    o.showDate,
    o.showFileName,
    o.showTakenAt,
    o.showFolderName,
    o.showLocation,
    o.showSettingsButton,
    o.showExcludeButton,
    o.showRotateButton ?? 'onTap',
  ].some((v) => v === 'onTap')
  const videoControlsOnTap =
    currentIsVideo.value && (o.showVideoControls ?? 'onTap') === 'onTap'
  return anyOnTap || momentPhotos.value.length > 0 || videoControlsOnTap
})

const showClock = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showClock, overlaysRevealed.value),
)
const showDate = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showDate, overlaysRevealed.value),
)
const showFileName = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showFileName, overlaysRevealed.value),
)
const showTakenAt = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showTakenAt, overlaysRevealed.value),
)
const showFolderName = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showFolderName, overlaysRevealed.value),
)
const showLocation = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showLocation, overlaysRevealed.value),
)
const showSettingsButton = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showSettingsButton, overlaysRevealed.value),
)
const showExcludeButton = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showExcludeButton, overlaysRevealed.value),
)
const showRotateButton = computed(() =>
  isOverlayVisible(cfg.value?.overlays.showRotateButton ?? 'onTap', overlaysRevealed.value),
)
const rotateRightSlots = computed(
  () => (showSettingsButton.value ? 1 : 0) + (showExcludeButton.value ? 1 : 0),
)

const clockZone = computed(() => cfg.value?.overlays.clockZone ?? 'bottomLeft')
const captionZone = computed(() => cfg.value?.overlays.captionZone ?? 'bottomRight')
const clockVisible = computed(() => showClock.value || showDate.value)
const captionVisible = computed(
  () => showFileName.value || showTakenAt.value || showFolderName.value || showLocation.value,
)
const isTopZone = (z: string) => z.startsWith('top')
const hasTopScrim = computed(
  () =>
    !!cfg.value &&
    ((clockVisible.value && isTopZone(clockZone.value)) ||
      (captionVisible.value && isTopZone(captionZone.value))),
)
const hasBottomScrim = computed(
  () =>
    !!cfg.value &&
    ((clockVisible.value && !isTopZone(clockZone.value)) ||
      (captionVisible.value && !isTopZone(captionZone.value))),
)

const cfg = computed(() => config.config)
const active = computed(() => config.display?.slideshowActive ?? true)
const nightClock = computed(() => config.display?.showNightClock ?? false)

/** Metadaten des ersten sichtbaren Bildes — Grundlage der Bildunterschrift. */
const currentEntry = computed(() => {
  const id = show.currentIds[0]
  return id ? (show.info[id] ?? null) : null
})

/** Effektiver Modus für Hochkant- und Extremformate (E-93). */
const portraitMode = computed<PortraitMode>(
  () => cfg.value?.portraitMode ?? (cfg.value?.pairMode ? 'pair' : 'fill'),
)

/** Bildmaße je sichtbarer Bild-ID für Beschnittverlust-Prüfung (E-93). */
const dimensions = computed<Record<string, { width: number; height: number }>>(() => {
  const out: Record<string, { width: number; height: number }> = {}
  for (const id of show.currentIds) {
    const entry = show.info[id]
    if (entry && entry.width > 0 && entry.height > 0) {
      out[id] = { width: entry.width, height: entry.height }
    }
  }
  return out
})

/** Lokaler Revisionszähler je Bild-ID nach manueller Drehung (E-94). */
const rotateRevs = ref<Record<string, number>>({})
const rotating = ref(false)

/** Cache-Busting-Revisionen je sichtbarer Bild-ID und Moment-Foto (E-94, E-95). */
const revisions = computed<Record<string, number>>(() => {
  const out: Record<string, number> = {}
  const ids = new Set<string>([
    ...show.currentIds,
    ...momentPhotos.value.map((p) => p.id),
    ...Object.keys(rotateRevs.value),
  ])
  for (const id of ids) {
    const deg =
      show.info[id]?.rotationDeg ??
      momentPhotos.value.find((p) => p.id === id)?.rotationDeg ??
      0
    const local = rotateRevs.value[id] ?? 0
    const rev = local > 0 ? local * 1000 + deg : deg
    if (rev > 0) out[id] = rev
  }
  return out
})

/** Normierte Fokuspunkte pro sichtbarer Bild-ID (E-92). */
const focalPoints = computed<Record<string, { x: number; y: number }>>(() => {
  const out: Record<string, { x: number; y: number }> = {}
  const enabled = cfg.value?.smartCrop ?? true
  for (const id of show.currentIds) {
    const entry = show.info[id]
    if (enabled && entry?.focalX != null && entry?.focalY != null) {
      out[id] = { x: entry.focalX, y: entry.focalY }
    } else {
      out[id] = { x: 0.5, y: 0.5 }
    }
  }
  return out
})

/** Höchstdauer eines Videos in der Diashow (E-88): 60 s. */
const VIDEO_MAX_SECONDS = 60
const slideStageRef = ref<InstanceType<typeof SlideStage> | null>(null)
const currentIsVideo = computed(() => currentEntry.value?.mediaKind === 'video')
const videoAutoplay = computed(() => cfg.value?.videoAutoplay ?? true)
const videoControlsMode = computed(() => cfg.value?.overlays.showVideoControls ?? 'onTap')
const videoMuted = ref(true)
/** Wurde das aktuelle Video gestartet (sofort bei Autoplay, sonst erst per Play, E-104)? */
const videoStarted = ref(true)
/** Lokale Pause nur für das laufende Video (wird beim Bildwechsel zurückgesetzt, E-96). */
const videoPaused = ref(false)
const videoCurrentTime = ref(0)
const videoDuration = ref(0)
const videoEffectivePlaying = computed(() => show.playing && videoStarted.value && !videoPaused.value)
const videoPlaying = computed(
  () =>
    show.playing &&
    videoStarted.value &&
    !videoPaused.value &&
    !show.suspended &&
    !show.zoomSuspended &&
    active.value,
)
/** Kompakte Video-Steuerung oben mittig (E-96, E-104): folgt overlays.showVideoControls. */
const showVideoControls = computed(() => {
  if (
    !currentIsVideo.value ||
    !active.value ||
    !show.hasImages ||
    momentPreviewIndex.value !== null
  ) {
    return false
  }
  const mode = videoControlsMode.value
  if (mode === 'off') return false
  if (mode === 'on') return true
  return overlaysRevealed.value || videoPaused.value || !show.playing
})

watch(
  videoAutoplay,
  (auto) => {
    if (!auto && videoCurrentTime.value === 0) videoStarted.value = false
    else if (auto) videoStarted.value = true
  },
  { immediate: true },
)
const videoTimeText = computed(() =>
  videoDuration.value > 0
    ? `${formatVideoTime(videoCurrentTime.value)} / ${formatVideoTime(videoDuration.value)}`
    : formatVideoTime(videoCurrentTime.value),
)

function onVideoTime(current: number, duration: number) {
  videoCurrentTime.value = current
  videoDuration.value = duration
}

async function toggleVideoPlay() {
  if (!videoStarted.value) {
    videoStarted.value = true
    videoPaused.value = false
    if (!show.playing) await show.togglePlaying()
    syncZoomSuspended()
    show.restartTimer()
    revealOverlays()
    return
  }
  if (!show.playing) {
    videoPaused.value = false
    await show.togglePlaying()
  } else {
    videoPaused.value = !videoPaused.value
  }
  syncZoomSuspended()
  revealOverlays()
}

async function replayVideo() {
  videoStarted.value = true
  videoPaused.value = false
  if (!show.playing) await show.togglePlaying()
  syncZoomSuspended()
  slideStageRef.value?.replayVideo()
  show.restartTimer()
  revealOverlays()
}

function toggleVideoMute() {
  videoMuted.value = !videoMuted.value
  revealOverlays()
}

async function resumeSlideshow() {
  if (!show.playing) await show.togglePlaying()
}

/** Geöffnetes In-App-OSM-Kartenmodal (E-89, E-95). */
const mapEntry = ref<CacheEntry | null>(null)
const mapLabel = computed(() => {
  if (!mapEntry.value || !cfg.value) return ''
  return formatLocation(
    mapEntry.value.locationCity,
    mapEntry.value.locationCountry,
    localeTag(cfg.value.language),
  )
})

function openLocationMap(entry?: CacheEntry) {
  const target = entry ?? currentEntry.value
  if (!target || target.latitude == null || target.longitude == null) return
  mapEntry.value = target
  syncZoomSuspended()
}

function closeLocationMap() {
  mapEntry.value = null
  syncZoomSuspended()
  if (momentOpen.value) resetMomentTimer()
}

/** Moment-Streifen & Großvorschau (E-91, E-95, E-97): Nachbarbilder im eingestellten Zeitfenster. */
const MOMENT_STRIP_IDLE_MS = 60_000
const momentPhotos = ref<CacheEntry[]>([])
const momentOpen = ref(false)
const momentPreviewIndex = ref<number | null>(null)
let momentTimer: ReturnType<typeof setTimeout> | null = null

const stageTransform = ref<StageTransform>({ ...IDENTITY_TRANSFORM })

function syncZoomSuspended() {
  show.setZoomSuspended(
    stageTransform.value.scale > 1.001 ||
      Boolean(stageTransform.value.uncropped) ||
      mapEntry.value !== null ||
      momentPreviewIndex.value !== null ||
      momentOpen.value ||
      videoPaused.value,
  )
}

function clearMomentTimer() {
  if (momentTimer) {
    clearTimeout(momentTimer)
    momentTimer = null
  }
}

function resetMomentTimer() {
  clearMomentTimer()
  if (!momentOpen.value) return
  momentTimer = setTimeout(() => {
    if (momentPreviewIndex.value !== null || mapEntry.value !== null) {
      resetMomentTimer()
      return
    }
    closeMomentStrip()
  }, MOMENT_STRIP_IDLE_MS)
}

function closeMomentStrip() {
  momentOpen.value = false
  clearMomentTimer()
  syncZoomSuspended()
  revealOverlays()
}

function onMomentStripInteract() {
  resetMomentTimer()
  revealOverlays()
}

const sourceNames = computed<Record<string, string>>(() => {
  const out: Record<string, string> = {}
  for (const s of config.sources) out[s.id] = s.name
  return out
})

let momentLoadSeq = 0

async function loadMomentPhotos(id: string | undefined) {
  momentOpen.value = false
  momentPreviewIndex.value = null
  clearMomentTimer()
  syncZoomSuspended()
  if (!id) {
    // Zwischen `nextSlide()` und `refreshInfo()` ist `currentEntry` für einen
    // Tick leer — Button dabei nicht ausblenden, sonst blinkt er bei jedem Wechsel.
    if (!show.hasImages) {
      momentLoadSeq++
      momentPhotos.value = []
    }
    return
  }
  const seq = ++momentLoadSeq
  try {
    const photos = await api.nearbyPhotos(id)
    if (seq === momentLoadSeq) momentPhotos.value = photos
  } catch {
    if (seq === momentLoadSeq) momentPhotos.value = []
  }
}

watch(
  () =>
    [
      currentEntry.value?.id,
      cfg.value?.overlays.momentWindow,
      cfg.value?.overlays.momentLimit,
    ] as const,
  ([id]) => {
    void loadMomentPhotos(id)
  },
  { immediate: true },
)

function toggleMomentStrip() {
  if (momentPhotos.value.length === 0) return
  if (momentOpen.value) {
    closeMomentStrip()
    return
  }
  momentOpen.value = true
  syncZoomSuspended()
  resetMomentTimer()
  revealOverlays()
}

function openMomentPreview(entry: CacheEntry) {
  const idx = momentPhotos.value.findIndex((p) => p.id === entry.id)
  momentPreviewIndex.value = idx >= 0 ? idx : 0
  clearMomentTimer()
  syncZoomSuspended()
  revealOverlays()
}

function closeMomentPreview() {
  momentPreviewIndex.value = null
  syncZoomSuspended()
  if (momentOpen.value) resetMomentTimer()
  revealOverlays()
}

async function rotateMomentPhoto(entry: CacheEntry) {
  if (entry.mediaKind === 'video' || rotating.value) return
  rotating.value = true
  try {
    const updated = await api.rotateImage(entry.id)
    momentPhotos.value = momentPhotos.value.map((p) => (p.id === entry.id ? updated : p))
    show.info[entry.id] = updated
    rotateRevs.value = {
      ...rotateRevs.value,
      [entry.id]: (rotateRevs.value[entry.id] ?? 0) + 1,
    }
    flash(t('slideshow.rotated'))
  } catch (e) {
    console.error('Foto drehen fehlgeschlagen', e)
  } finally {
    rotating.value = false
  }
}

async function excludeMomentPhoto(entry: CacheEntry) {
  try {
    await api.excludeImage(entry.id)
    momentPhotos.value = momentPhotos.value.filter((p) => p.id !== entry.id)
    flash(t('slideshow.excluded'))
    if (momentPhotos.value.length === 0) {
      momentOpen.value = false
      clearMomentTimer()
      closeMomentPreview()
    }
  } catch (e) {
    console.error('Foto ausblenden fehlgeschlagen', e)
  }
}

function onVideoEnded() {
  if (videoPlaying.value) void show.next()
}

function onVideoError() {
  console.warn('Video nicht abspielbar, schalte zum nächsten Bild weiter')
  if (videoPlaying.value) void show.next()
}

const currentSourceName = computed(() => {
  const sourceId = currentEntry.value?.sourceId
  return config.sources.find((s) => s.id === sourceId)?.name ?? ''
})

const isEmpty = computed(() => config.ready && !show.hasImages)

/**
 * Die Pause wird dauerhaft angezeigt, nicht nur beim Umschalten (E-21).
 *
 * Ein Rahmen, der stehenbleibt, sieht sonst aus wie einer, der hängt. Der
 * kurze Hinweis war genau dann verschwunden, wenn jemand später davorstand und
 * sich fragte, warum sich nichts mehr tut.
 *
 * Nicht im Nachtmodus: dort soll der Schirm dunkel bleiben (FA-54), und dass
 * nichts weiterläuft, ist die erwartete Lage.
 */
const paused = computed(() => show.hasImages && !show.playing && active.value)

/* Ein dauerhaftes Abzeichen ist genau das statische Overlay, gegen das NF-07
 * gedacht ist — eine Pause kann Tage dauern. Es wandert deshalb wie Uhr und
 * Bildunterschrift. */
const { transform: pausedShift } = usePixelShift(
  computed(() => cfg.value?.overlays.pixelShift ?? true),
)

/**
 * Wie viele Fotos auf Freigabe warten (F4, E-31).
 *
 * Nur eine Zahl statt einer Liste: der Hinweis steht neben einem laufenden
 * Bild und soll die Bruecke nicht belasten (R-03). Nachgezaehlt wird beim
 * Start und nach jedem Sync — oefter waere Rechenzeit ohne Anlass (NF-06).
 */
const waiting = ref(0)

const showWaiting = computed(
  () => waiting.value > 0 && (cfg.value?.overlays.showQuarantineHint ?? true) && active.value,
)

async function countWaiting() {
  waiting.value = await api.quarantineCount()
}

/**
 * Der Hinweis führt dorthin, wo die wartenden Fotos zu sehen sind: in den
 * Bild-Browser, Filter „Wartet auf Freigabe". Vorher öffnete er die
 * Einstellungen bei den Quellen, wo von den Fotos nichts zu sehen ist.
 */
function openQuarantine() {
  router.push({ path: '/settings', query: { pane: 'images', filter: 'quarantine' } })
}

/**
 * Aufwachzeit für die Nachtuhr — nur, wenn der Zeitplan sie bestimmt.
 *
 * Ohne Zeitplan ruht der Rahmen, weil Home Assistant ihn schlafen gelegt hat,
 * und zwar bis zum Gegenbefehl (FA-55). „Ruhemodus bis 07:00" nannte dann
 * eine Zeit, zu der nichts geschieht. Mit Zeitplan stimmt die Zeit auch nach
 * einem Fernbefehl: der verfällt beim nächsten Umschalten des Plans.
 */
const resumeAt = computed(() =>
  cfg.value?.schedule.enabled ? cfg.value.schedule.activeFrom : null,
)

// ── Gesten (FA-41, FA-43) ────────────────────────────────────────────────────

/**
 * Ohne Bilder tut keine Geste etwas.
 *
 * Sonst schaltet ein Tipp auf den leeren Schirm die Diashow unbemerkt ab —
 * sichtbar wird das erst, wenn nach dem ersten Sync nichts weiterläuft und
 * niemand weiß, warum.
 */
function whenReady(action: () => void) {
  return () => {
    if (show.hasImages) action()
  }
}

let brightnessBase = 80
let brightnessCurrent = 80

const gestures = createGestureRecognizer({
  onSwipeLeft: whenReady(() => void show.next()),
  onSwipeRight: whenReady(() => void show.prev()),

  // Tippzonen (E-91, E-97): Ist die Moment-Leiste offen, schließt ein Tipp aufs
  // Foto zuerst die Leiste. Sind „Bei Tipp“-Overlays aktiv, öffnet der 1. Tipp
  // links/rechts erst die Info-Pane; erst ein 2. Tipp blättert. Wischen blättert
  // weiterhin sofort.
  onTapRight: whenReady(() => {
    if (momentOpen.value) {
      closeMomentStrip()
      return
    }
    if (hasOnTapOverlays.value && !overlaysWereOpenAtDown) {
      revealOverlays()
      return
    }
    revealOverlays()
    void show.next()
  }),
  onTapLeft: whenReady(() => {
    if (momentOpen.value) {
      closeMomentStrip()
      return
    }
    if (hasOnTapOverlays.value && !overlaysWereOpenAtDown) {
      revealOverlays()
      return
    }
    revealOverlays()
    void show.prev()
  }),
  onTapCenter: whenReady(async () => {
    if (momentOpen.value) {
      closeMomentStrip()
      return
    }
    // FA-46, E-73, E-79: Ist eine Smart-Home-Oberfläche eingetragen, öffnet die
    // Mitte sie statt zu pausieren — auch im Nachtmodus (mit temporärer
    // Tageshelligkeit). Auf dem Desktop bleibt es die Pause.
    if (config.smartHomeEnabled && (await show.openSmartHome(t('smartHome.back')))) return
    await show.togglePlaying()
    // Kein kurzer Hinweis: den Zustand zeigt das Abzeichen, solange er gilt.
    flash('')
  }),

  // Der lange Druck bleibt immer erreichbar — er ist der Weg in die
  // Einstellungen und wird gerade im leeren Zustand gebraucht (FA-43).
  onLongPress: () => router.push('/settings'),

  // Vertikales 1-Finger-Wischen: Displayhelligkeit in 5-%-Schritten (E-83).
  // Wie E-48 übernimmt der Wisch die Regelung, falls `deviceControlled` an war.
  canBrightness: () => show.hasImages && active.value,
  onBrightnessStart: () => {
    const b = cfg.value?.brightness
    const base = b?.deviceControlled
      ? (config.display?.brightness || b.level || 80)
      : (b?.level ?? 80)
    brightnessBase = Math.max(1, Math.min(100, base))
    brightnessCurrent = brightnessBase
  },
  onBrightnessDelta: (deltaPercent) => {
    const next = Math.max(1, Math.min(100, brightnessBase + deltaPercent))
    if (next === brightnessCurrent) return
    brightnessCurrent = next
    flash(t('slideshow.brightnessLevel', { level: next }))
    void config.patch((d) => {
      d.brightness.deviceControlled = false
      d.brightness.level = next
    })
  },
  onBrightnessEnd: () => {
    flash(t('slideshow.brightnessLevel', { level: brightnessCurrent }))
  },

  // Temporärer Pinch-to-Zoom 1×–4× (E-84) und Pinch-Out auf Originalbild (E-101).
  canZoom: () => show.hasImages && active.value,
  canUnzoom: () => cfg.value?.fitMode === 'cover' && show.hasImages && active.value,
  onTransform: (tr) => {
    stageTransform.value = tr
    syncZoomSuspended()
  },
})

// Bei Bildwechsel (z. B. über Home Assistant) Zoom sofort zurücksetzen (E-84),
// Videoton wieder auf stumm stellen (E-88) und lokale Video-Pause lösen (E-96).
watch(
  () => show.slide,
  () => {
    gestures.resetZoom()
    videoMuted.value = true
    videoStarted.value = videoAutoplay.value
    videoPaused.value = false
    videoCurrentTime.value = 0
    videoDuration.value = 0
    syncZoomSuspended()
  },
)

/**
 * Das Zahnrad öffnet die Einstellungen — immer.
 *
 * Vorher hing es an `protectSettings` und tat bei der Voreinstellung gar
 * nichts: ein Knopf, der aussieht wie ein Knopf und keiner ist.
 *
 * Der Schutz aus FA-43 bleibt trotzdem gewahrt. Er richtet sich gegen
 * *versehentliche* Bedienung — die droht beim flächigen Tippen, nicht bei
 * einem 44 Pixel großen Ziel in der Ecke. Wer auch das nicht will, blendet das
 * Zahnrad in den Einstellungen aus; dann bleibt nur der lange Druck.
 */
function openSettings() {
  router.push('/settings')
}

/**
 * Jede Berührung, die hier ankommt, beweist: über der Diashow liegt keine
 * Smart-Home-Ansicht mehr. Ging das Schließen-Ereignis verloren, läuft die
 * Diashow spätestens jetzt weiter (NF-01).
 */
function onPointerDown(e: PointerEvent) {
  overlaysWereOpenAtDown = overlaysRevealed.value
  show.resumeFromSmartHome()
  revealOverlays()
  try {
    ;(e.currentTarget as HTMLElement | null)?.setPointerCapture?.(e.pointerId)
  } catch {
    // Synthetische oder bereits beendete Pointer-IDs ignorieren.
  }
  gestures.down(e.clientX, e.clientY, e.pointerId)
}

function onPointerMove(e: PointerEvent) {
  const el = e.currentTarget as HTMLElement
  gestures.move(e.clientX, e.clientY, e.pointerId, el.clientWidth, el.clientHeight)
}

function onPointerUp(e: PointerEvent) {
  const el = e.currentTarget as HTMLElement
  gestures.up(e.clientX, e.clientY, el.clientWidth, e.pointerId)
}

function onPointerCancel(e: PointerEvent) {
  gestures.cancel(e.pointerId)
}

function flash(message: string) {
  if (toastTimer) clearTimeout(toastTimer)
  toast.value = message || null
  if (message) toastTimer = setTimeout(() => (toast.value = null), 2200)
}

async function excludeCurrent() {
  if (await show.excludeCurrent()) flash(t('slideshow.excluded'))
}

async function rotateCurrent() {
  const entry = currentEntry.value
  if (!entry || entry.mediaKind === 'video' || rotating.value) return
  rotating.value = true
  revealOverlays()
  try {
    const updated = await api.rotateImage(entry.id)
    show.info[entry.id] = updated
    rotateRevs.value = {
      ...rotateRevs.value,
      [entry.id]: (rotateRevs.value[entry.id] ?? 0) + 1,
    }
    flash(t('slideshow.rotated'))
  } catch (e) {
    console.error('Foto drehen fehlgeschlagen', e)
  } finally {
    rotating.value = false
  }
}

let unlistenSync: (() => void) | null = null

onMounted(async () => {
  await api.initMediaServer()
  // Wie das Laden der Konfiguration in App.vue (E-54): scheitert der Start
  // der Diashow, stünde der Rahmen ohne Taktgeber still und sähe aus wie
  // einer, der hängt. Also wiederholen; `dispose` räumt die Hörer eines
  // abgebrochenen Versuchs weg.
  await retryUntilResolved(
    async () => {
      show.dispose()
      await show.start(
        () =>
          currentIsVideo.value && videoStarted.value
            ? VIDEO_MAX_SECONDS
            : (cfg.value?.intervalSeconds ?? 30),
        () => active.value,
      )
    },
    {
      onError: (e, attempt) =>
        console.error(`Diashow nicht gestartet (Versuch ${attempt}), es folgt ein weiterer`, e),
    },
  )
  void countWaiting()
  // Nach jedem Sync neu zaehlen: dann und nur dann kann sich die Zahl
  // aendern, ohne dass jemand am Rahmen etwas getan hat.
  unlistenSync = await listen(EVENTS.sync, () => void countWaiting())
})

onBeforeUnmount(() => {
  gestures.resetZoom()
  clearMomentTimer()
  show.setZoomSuspended(false)
  unlistenSync?.()
  show.dispose()
  if (toastTimer) clearTimeout(toastTimer)
  if (revealTimer) clearTimeout(revealTimer)
})
</script>

<template>
  <div
    class="slideshow ss-always-dark"
    @pointerdown="onPointerDown"
    @pointermove="onPointerMove"
    @pointerup="onPointerUp"
    @pointercancel="onPointerCancel"
    @dragstart.prevent
    @contextmenu.prevent
  >
    <SlideStage
      v-if="cfg"
      ref="slideStageRef"
      :slide="show.slide"
      :fit-mode="cfg.fitMode"
      :portrait-mode="portraitMode"
      :dimensions="dimensions"
      :revisions="revisions"
      :transition-enabled="cfg.transition.enabled"
      :transition-ms="cfg.transition.durationMs"
      :ken-burns="cfg.kenBurns"
      :live-frame="show.liveFrame"
      :stage-transform="stageTransform"
      :is-video="currentIsVideo"
      :playing="videoPlaying"
      :muted="videoMuted"
      :focal-points="focalPoints"
      @video-ended="onVideoEnded"
      @video-error="onVideoError"
      @video-time="onVideoTime"
    />

    <!-- Verlauf für die Lesbarkeit der Einblendungen — folgt den belegten Rändern (E-90). -->
    <div v-if="hasTopScrim" class="scrim scrim-top" aria-hidden="true" />
    <div v-if="hasBottomScrim" class="scrim scrim-bottom" aria-hidden="true" />

    <template v-if="cfg && show.hasImages">
      <ClockOverlay
        :show-clock="showClock"
        :show-date="showDate"
        :clock-style="cfg.overlays.clockStyle"
        :zone="clockZone"
        :scale="cfg.overlays.clockScale ?? 'medium'"
        :pixel-shift="cfg.overlays.pixelShift"
        :language="cfg.language"
      />
      <CaptionOverlay
        :entry="currentEntry"
        :source-name="currentSourceName"
        :show-file-name="showFileName"
        :show-taken-at="showTakenAt"
        :show-folder-name="showFolderName"
        :show-location="showLocation"
        :zone="captionZone"
        :scale="cfg.overlays.captionScale ?? 'medium'"
        :pixel-shift="cfg.overlays.pixelShift"
        :language="cfg.language"
        @open-map="openLocationMap"
      />
    </template>

    <LocationMapModal
      v-if="mapEntry && mapEntry.latitude != null && mapEntry.longitude != null"
      :label="mapLabel"
      :latitude="mapEntry.latitude"
      :longitude="mapEntry.longitude"
      @close="closeLocationMap"
    />

    <Transition name="fade">
      <MomentStrip
        v-if="momentOpen && momentPhotos.length > 0 && active"
        :photos="momentPhotos"
        :current-id="currentEntry?.id ?? null"
        :revisions="revisions"
        @preview="openMomentPreview"
        @close="closeMomentStrip"
        @interact="onMomentStripInteract"
      />
    </Transition>

    <MomentPreviewModal
      v-if="momentPreviewIndex !== null && momentPhotos.length > 0 && cfg"
      :photos="momentPhotos"
      :initial-index="momentPreviewIndex"
      :source-names="sourceNames"
      :revisions="revisions"
      :language="cfg.language"
      @close="closeMomentPreview"
      @open-map="openLocationMap"
      @rotate="rotateMomentPhoto"
      @exclude="excludeMomentPhoto"
    />

    <!-- Leerer Zustand: Erstinbetriebnahme soll ohne Anleitung gelingen (NF-08). -->
    <div v-if="isEmpty" class="empty">
      <h1 class="ss-wordmark">{{ t('app.name') }}</h1>
      <p class="empty-title">{{ t('slideshow.empty') }}</p>
      <p class="empty-hint">{{ t('slideshow.emptyHint') }}</p>
      <SsButton variant="primary" class="empty-action" @click="router.push('/settings')">
        {{ t('slideshow.addSource') }}
      </SsButton>
    </div>

    <!-- Nachtmodus liegt über allem (FA-54). -->
    <NightClock
      v-if="!active && nightClock && cfg"
      :resume-at="resumeAt"
      :clock-style="cfg.schedule.nightClockStyle"
      :pixel-shift="cfg.overlays.pixelShift"
    />

    <!-- Pausenzustand und kurze Rückmeldungen stehen übereinander, damit
         sich beides nicht überdeckt, wenn während der Pause ein Bild
         ausgeblendet wird. -->
    <div class="top-stack">
      <Transition name="fade">
        <div
          v-if="showVideoControls"
          class="video-controls"
          :class="{ 'is-paused': !videoEffectivePlaying }"
          role="group"
          :aria-label="t('slideshow.videoControls')"
          @pointerdown.stop
        >
          <button
            class="video-ctrl-btn"
            :class="{ accent: !videoEffectivePlaying }"
            :aria-label="videoEffectivePlaying ? t('slideshow.pauseVideo') : t('slideshow.playVideo')"
            :title="videoEffectivePlaying ? t('slideshow.pauseVideo') : t('slideshow.playVideo')"
            @click.stop="toggleVideoPlay"
          >
            <svg v-if="videoEffectivePlaying" width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <rect x="6" y="4" width="4" height="16" rx="1.2" />
              <rect x="14" y="4" width="4" height="16" rx="1.2" />
            </svg>
            <svg v-else width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
              <path d="M7 4.5 L20 12 L7 19.5 Z" />
            </svg>
          </button>

          <button
            class="video-ctrl-btn"
            :aria-label="t('slideshow.replayVideo')"
            :title="t('slideshow.replayVideo')"
            @click.stop="replayVideo"
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M3 12a9 9 0 1 0 2.64-6.36" />
              <path d="M3 3v6h6" />
            </svg>
          </button>

          <button
            class="video-ctrl-btn"
            :aria-label="videoMuted ? t('slideshow.unmuteVideo') : t('slideshow.muteVideo')"
            :title="videoMuted ? t('slideshow.unmuteVideo') : t('slideshow.muteVideo')"
            @click.stop="toggleVideoMute"
          >
            <svg v-if="videoMuted" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M11 5 L6 9 H2 V15 H6 L11 19 Z" />
              <path d="M22 9 L16 15 M16 9 L22 15" />
            </svg>
            <svg v-else width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M11 5 L6 9 H2 V15 H6 L11 19 Z" />
              <path d="M15.5 8.5 A5 5 0 0 1 15.5 15.5" />
              <path d="M19 5 A10 10 0 0 1 19 19" />
            </svg>
          </button>

          <span class="video-time" aria-live="off">{{ videoTimeText }}</span>
        </div>
      </Transition>

      <Transition name="fade">
        <button
          v-if="paused && !currentIsVideo"
          type="button"
          class="paused"
          :style="{ transform: pausedShift }"
          :aria-label="t('slideshow.resume')"
          :title="t('slideshow.resume')"
          @pointerdown.stop
          @pointerup.stop
          @click.stop="resumeSlideshow"
        >
          <svg width="13" height="15" viewBox="0 0 12 14" aria-hidden="true">
            <rect x="0" y="0" width="4" height="14" rx="1.4" fill="currentColor" />
            <rect x="8" y="0" width="4" height="14" rx="1.4" fill="currentColor" />
          </svg>
          {{ t('slideshow.paused') }}
        </button>
      </Transition>
      <Transition name="fade">
        <button
          v-if="showWaiting"
          class="waiting"
          @pointerdown.stop
          @pointerup.stop
          @click.stop="openQuarantine"
        >
          {{ t('slideshow.waiting', { n: waiting }, waiting) }}
        </button>
      </Transition>

      <Transition name="fade">
        <div v-if="toast && momentPreviewIndex === null" class="toast">{{ toast }}</div>
      </Transition>
    </div>

    <Transition name="fade">
      <div v-if="toast && momentPreviewIndex !== null" class="toast modal-toast">{{ toast }}</div>
    </Transition>

    <!-- Schaltflächen oben rechts. Beide einzeln abschaltbar wie Uhr und
         Datum (FA-07), beide im Entwurf nicht vorgesehen — wer den Rahmen
         puristisch will, blendet sie aus.

         `@pointerdown.stop` ist nötig, nicht nur `@click.stop`: die
         Gestenerkennung des Containers hört auf Pointer-Ereignisse, und die
         laufen vor dem Klick. Ohne das schaltete ein Tipp auf die Schaltfläche
         zusätzlich ein Bild weiter, und langes Drücken öffnete die
         Einstellungen. -->
    <Transition name="fade">
      <button
        v-if="overlaysRevealed && momentPhotos.length > 0 && active"
        class="corner-button moment-hint"
        :class="{ active: momentOpen }"
        :aria-label="t('moment.openStrip')"
        :title="t('moment.openStrip')"
        @pointerdown.stop
        @click.stop="toggleMomentStrip"
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
          <rect x="3" y="5" width="18" height="14" rx="2" />
          <path d="M8 5 V19 M16 5 V19" />
        </svg>
        <span class="moment-count">{{ momentPhotos.length }}</span>
      </button>
    </Transition>

    <Transition name="fade">
      <button
        v-if="!isEmpty && showSettingsButton"
        class="corner-button settings-hint"
        :title="t('slideshow.openSettings')"
        :aria-label="t('slideshow.openSettings')"
        @pointerdown.stop
        @click.stop="openSettings"
      >
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <circle cx="12" cy="12" r="3.2" />
          <path d="M19.2 14.6a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.55v.17a2 2 0 0 1-4 0v-.09a1.7 1.7 0 0 0-1.11-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.55-1.03H2.6a2 2 0 0 1 0-4h.09A1.7 1.7 0 0 0 4.24 8.4a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h.08A1.7 1.7 0 0 0 9.71 2.5v-.17a2 2 0 0 1 4 0v.09a1.7 1.7 0 0 0 1.03 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v.08a1.7 1.7 0 0 0 1.55 1.03h.17a2 2 0 0 1 0 4h-.09a1.7 1.7 0 0 0-1.55 1.03z" />
        </svg>
      </button>
    </Transition>

    <Transition name="fade">
      <button
        v-if="show.hasImages && active && !currentIsVideo && showRotateButton"
        class="corner-button rotate-hint"
        :style="{ right: `calc(24px + ${rotateRightSlots} * (var(--ss-touch-target) + 8px))` }"
        :aria-label="t('slideshow.rotateImage')"
        :title="t('slideshow.rotateImage')"
        :disabled="rotating"
        @pointerdown.stop
        @click.stop="rotateCurrent"
      >
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="M21 12a9 9 0 1 1-2.64-6.36" />
          <path d="M21 3v6h-6" />
        </svg>
      </button>
    </Transition>

    <Transition name="fade">
      <button
        v-if="show.hasImages && active && showExcludeButton"
        class="corner-button exclude-hint"
        :class="{ alone: !showSettingsButton }"
        :aria-label="t('slideshow.excludeImage')"
        :title="t('slideshow.excludeImage')"
        @pointerdown.stop
        @click.stop="excludeCurrent"
      >
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="M17.94 17.94A10.1 10.1 0 0 1 12 20c-7 0-10-8-10-8a18.5 18.5 0 0 1 5.06-5.94M9.9 4.24A9.1 9.1 0 0 1 12 4c7 0 10 8 10 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24" />
          <path d="M2 2 L22 22" />
        </svg>
      </button>
    </Transition>
  </div>
</template>

<style scoped>
.slideshow {
  position: relative;
  width: 100%;
  height: 100%;
  background: var(--ss-bg);
  overflow: hidden;
  cursor: none;
  /* Alle Touch-Gesten (Wischen, Pinch-to-Zoom, Helligkeit) gehören der App,
     nicht dem WebView-Pan/Zoom (E-82, E-84). */
  touch-action: none;
}

.scrim {
  position: absolute;
  left: 0;
  right: 0;
  height: 220px;
  pointer-events: none;
}

.scrim-bottom {
  bottom: 0;
  background: var(--ss-clock-scrim);
}

.scrim-top {
  top: 0;
  background: linear-gradient(to bottom, rgba(0, 0, 0, 0.48), transparent);
}

.empty {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  text-align: center;
  padding: var(--ss-space-4);
}

/* `h1` bringt sonst Fettdruck mit, und Cormorant liegt nur bis 400 bei —
   der Browser fettete die Wortmarke dann künstlich. */
.empty .ss-wordmark {
  font-size: var(--ss-fs-brand-lg);
  font-weight: 400;
  margin-bottom: 12px;
}

.empty-title {
  font-size: var(--ss-fs-l);
  color: var(--ss-text-strong);
}

.empty-hint {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
  max-width: 32ch;
}

/* Der einzige Knopf dieser Ansicht und der Weg aus ihr heraus: Primär (E-58),
   vorher ein Rand in Messing. */
.empty-action {
  margin-top: var(--ss-space-2);
}

.top-stack {
  position: absolute;
  top: 32px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  pointer-events: none;
  z-index: 20;
}

/* Messing statt Off-White: das Abzeichen meldet einen Zustand, keine Meldung.
   Dieselbe Rolle hat die Farbe in der Zeitplan-Anzeige der Einstellungen. */
.paused {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 9px 20px;
  background: var(--ss-overlay-scrim);
  border: 1px solid var(--ss-border-strong);
  border-radius: var(--ss-radius-pill);
  color: var(--ss-accent);
  font-size: var(--ss-fs-s);
  font-weight: 500;
  letter-spacing: 0.2em;
  text-transform: uppercase;
  pointer-events: auto;
  cursor: pointer;
  /* Wie bei den übrigen Einblendungen: langsam genug, um nicht als Bewegung
     wahrgenommen zu werden (NF-07). */
  transition: transform 4s ease-in-out;
}

/* Wie das Pausen-Abzeichen in Messing: beides meldet einen Zustand, der eine
   Handlung nahelegt. Anders als jenes ist der Hinweis anklickbar und fuehrt in
   den Bild-Browser -- deshalb faengt er Zeigerereignisse ab, waehrend der
   Stapel darueber sie durchlaesst. */
.waiting {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 20px;
  border: 1px solid var(--ss-border-strong);
  border-radius: var(--ss-radius-pill);
  background: var(--ss-overlay-scrim);
  color: var(--ss-accent);
  font-size: var(--ss-fs-s);
  font-weight: 500;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  pointer-events: auto;
}

.toast {
  padding: 10px 22px;
  background: var(--ss-overlay-scrim);
  border: 1px solid var(--ss-border-strong);
  border-radius: var(--ss-radius-pill);
  color: var(--ss-text-body);
  font-size: var(--ss-fs-m);
  letter-spacing: 0.04em;
}

.modal-toast {
  position: fixed;
  top: 28px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 60;
  pointer-events: none;
}

.corner-button {
  position: absolute;
  top: 24px;
  width: var(--ss-touch-target);
  height: var(--ss-touch-target);
  min-height: var(--ss-touch-target);
  display: flex;
  align-items: center;
  justify-content: center;
  border: 1px solid transparent;
  border-radius: var(--ss-radius-pill);
  color: rgba(242, 239, 233, 0.28);
  transition: color var(--ss-transition), border-color var(--ss-transition);
  z-index: 15;
}

.video-controls {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 12px 4px 6px;
  background: var(--ss-overlay-scrim);
  backdrop-filter: blur(12px);
  -webkit-backdrop-filter: blur(12px);
  border: 1px solid var(--ss-border-strong);
  border-radius: var(--ss-radius-pill);
  color: var(--ss-text-body);
  pointer-events: auto;
}

.video-controls.is-paused {
  border-color: var(--ss-accent);
}

.video-ctrl-btn {
  width: 36px;
  height: 36px;
  min-width: 36px;
  min-height: 36px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: var(--ss-radius-pill);
  color: var(--ss-text-body);
  transition: color var(--ss-transition), background-color var(--ss-transition);
}

.video-ctrl-btn.accent {
  color: var(--ss-accent);
}

.video-ctrl-btn:active {
  background: rgba(255, 255, 255, 0.1);
  color: var(--ss-accent);
}

.video-time {
  margin-left: 4px;
  padding-left: 8px;
  border-left: 1px solid var(--ss-border-strong);
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  color: var(--ss-text-body);
  white-space: nowrap;
}

.settings-hint {
  right: 24px;
}

.moment-hint {
  left: 24px;
  width: auto;
  padding: 0 12px;
  gap: 6px;
  background: var(--ss-overlay-scrim);
  border-color: var(--ss-border-strong);
  color: var(--ss-text-body);
}

.moment-hint.active {
  border-color: var(--ss-accent);
  color: var(--ss-accent);
}

.moment-count {
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.exclude-hint {
  right: calc(24px + var(--ss-touch-target) + 8px);
}

/* Ohne Zahnrad rückt das Auge an dessen Platz. */
.exclude-hint.alone {
  right: 24px;
}

.corner-button:active {
  color: var(--ss-accent);
  border-color: var(--ss-border-strong);
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.3s ease;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
