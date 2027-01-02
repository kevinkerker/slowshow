<script setup lang="ts">
/**
 * Die Bildbühne: zeigt das aktuelle Bild bzw. Bildpaar und blendet weich um.
 *
 * NF-16 wörtlich genommen — es sind **immer genau zwei** Ebenen im DOM, egal
 * wie lange die Diashow läuft. Umgeblendet wird ausschließlich über `opacity`
 * und `transform`; beide Eigenschaften bearbeitet der Compositor, ohne das
 * Layout neu zu berechnen. Genau das ist der Unterschied zwischen einer
 * flüssigen und einer ruckelnden Überblendung auf einem alten Tablet (R-02).
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { stageUrl, videoUrl } from '@/lib/api'
import type { StageTransform } from '@/composables/useGestures'
import type { FitMode, LiveFrame, PortraitMode, Slide } from '@/lib/types'

const props = defineProps<{
  slide: Slide | null
  fitMode: FitMode
  /** Umgang mit Hochkant- und Extremformaten bei „Ausfüllen“ (E-93). */
  portraitMode?: PortraitMode
  /** Bildmaße je Bild-ID für Beschnittverlust-Berechnung (E-93). */
  dimensions?: Record<string, { width: number; height: number }>
  /** Cache-Busting-Revision je Bild-ID nach manueller Drehung (E-94). */
  revisions?: Record<string, number>
  transitionEnabled: boolean
  transitionMs: number
  kenBurns: boolean
  /**
   * Neuestes Einzelbild eines Kamerastroms (E-67). Wechselt nur die Quelle
   * des Bildes, nicht die Ebene — ein Livebild blendet nicht bei jedem
   * Einzelbild über.
   */
  liveFrame?: LiveFrame | null
  /** Drag-Versatz beim horizontalen Wischen (E-82) oder Pinch-to-Zoom (E-84). */
  stageTransform?: StageTransform
  /** Ist der aktuelle Slide ein Video (FA-11, E-88)? */
  isVideo?: boolean
  /** Läuft die Wiedergabe gerade (pausiert auch das Video, E-88)? */
  playing?: boolean
  /** Videoton stummgeschaltet (Standard true, E-88). */
  muted?: boolean
  /** Normierte Fokuspunkte je Bild-ID fuer Smart Crop & Ken Burns (E-92). */
  focalPoints?: Record<string, { x: number; y: number }>
}>()

const emit = defineEmits<{
  videoEnded: []
  videoError: []
  videoTime: [current: number, duration: number]
}>()

const videoRefs = ref<HTMLVideoElement[]>([])
const stageRef = ref<HTMLElement | null>(null)
const stageWidth = ref(typeof window !== 'undefined' && window.innerWidth > 0 ? window.innerWidth : 1920)
const stageHeight = ref(typeof window !== 'undefined' && window.innerHeight > 0 ? window.innerHeight : 1080)

let resizeObserver: ResizeObserver | null = null

onMounted(() => {
  const el = stageRef.value
  if (!el) return
  if (el.clientWidth > 0 && el.clientHeight > 0) {
    stageWidth.value = el.clientWidth
    stageHeight.value = el.clientHeight
  }
  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const { width, height } = entry.contentRect
        if (width > 0 && height > 0) {
          stageWidth.value = width
          stageHeight.value = height
        }
      }
    })
    resizeObserver.observe(el)
  }
})

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
})

const zoomed = computed(() => (props.stageTransform?.scale ?? 1) > 1.001)
const uncropped = computed(() => Boolean(props.stageTransform?.uncropped))

const transformStyle = computed(() => {
  const t = props.stageTransform
  if (!t || (t.scale === 1 && t.x === 0 && t.y === 0)) {
    return {
      transform: 'translate3d(0px, 0px, 0px) scale(1)',
      transition: t?.active ? 'none' : 'transform 220ms cubic-bezier(0.2, 0.8, 0.2, 1)',
    }
  }
  return {
    transform: `translate3d(${t.x}px, ${t.y}px, 0px) scale(${t.scale})`,
    transition: t.active ? 'none' : 'transform 220ms cubic-bezier(0.2, 0.8, 0.2, 1)',
  }
})

interface Layer {
  slide: Slide | null
  /** Wechselt bei jedem Belegen — setzt die Ken-Burns-Animation neu an. */
  generation: number
  /** Merkt sich pro Ebene, ob sie ein Video zeigt, damit beim Ausblenden kein <img>-Fallback erscheint (E-88). */
  isVideo: boolean
}

const layers = ref<[Layer, Layer]>([
  { slide: null, generation: 0, isVideo: false },
  { slide: null, generation: 0, isVideo: false },
])
const front = ref(0)
let generation = 0

function frontVideoElement(): HTMLVideoElement | null {
  const layer = String(front.value)
  return videoRefs.value.find((el) => el.dataset.layer === layer) ?? videoRefs.value[0] ?? null
}

watch(
  [() => props.playing, videoRefs, front],
  () => {
    const activeEl = frontVideoElement()
    for (const el of videoRefs.value) {
      if (props.playing === false || el !== activeEl || el.ended) el.pause()
      else void el.play().catch(() => {})
    }
  },
  { flush: 'post' },
)

/** Merkt sich die letzten Fokuspunkte der aktiven Ebenen, damit beim
 * Ueberblenden das ausblendende Bild nicht kurz zur Mitte springt (E-92). */
const lastFocal = ref<Record<string, { x: number; y: number }>>({})
const lastDimensions = ref<Record<string, { width: number; height: number }>>({})
const lastRevisions = ref<Record<string, number>>({})

watch(
  () => props.focalPoints,
  (next) => {
    if (!next) return
    for (const [id, fp] of Object.entries(next)) {
      lastFocal.value[id] = fp
    }
  },
  { immediate: true, deep: true },
)

watch(
  () => props.dimensions,
  (next) => {
    if (!next) return
    for (const [id, dim] of Object.entries(next)) {
      lastDimensions.value[id] = dim
    }
  },
  { immediate: true, deep: true },
)

watch(
  () => props.revisions,
  (next) => {
    if (!next) return
    for (const [id, rev] of Object.entries(next)) {
      lastRevisions.value[id] = rev
    }
  },
  { immediate: true, deep: true },
)

function urlFor(id: string): string {
  const rev = props.revisions?.[id] ?? lastRevisions.value[id]
  return stageUrl(id, props.liveFrame, rev)
}

/**
 * Prüft, ob ein Einzelbild im Modus „Ausfüllen“ wegen stark abweichendem
 * Seitenverhältnis (> 35 % Beschnittverlust) über einem weichgezeichneten
 * Hintergrund unbeschnitten dargestellt werden soll (E-93).
 */
function useBlurredBackdrop(layer: Layer, index: number, id: string): boolean {
  if (props.fitMode !== 'cover') return false
  if (layer.slide?.kind !== 'single') return false
  if (layer.isVideo || (index === front.value && props.isVideo)) return false
  if ((props.portraitMode ?? 'fill') === 'fill') return false

  const dim = props.dimensions?.[id] ?? lastDimensions.value[id]
  if (!dim || dim.width <= 0 || dim.height <= 0) return false

  const sW = stageWidth.value > 0 ? stageWidth.value : 1920
  const sH = stageHeight.value > 0 ? stageHeight.value : 1080
  const stageRatio = sW / sH
  const imgRatio = dim.width / dim.height
  const cropLoss = 1 - Math.min(imgRatio / stageRatio, stageRatio / imgRatio)
  return cropLoss > 0.35
}

function effectiveFitMode(layer: Layer, index: number, id: string): FitMode {
  if (useBlurredBackdrop(layer, index, id)) return 'contain'
  if (index === front.value && uncropped.value) return 'contain'
  return props.fitMode
}

function focalStyle(id: string, centered = false) {
  if (centered) {
    return {
      objectPosition: '50% 50%',
      transformOrigin: '50% 50%',
    }
  }
  const fp = props.focalPoints?.[id] ?? lastFocal.value[id]
  const x = fp ? Math.round(fp.x * 1000) / 10 : 50
  const y = fp ? Math.round(fp.y * 1000) / 10 : 50
  const pos = `${x}% ${y}%`
  return {
    objectPosition: pos,
    transformOrigin: pos,
  }
}

watch(
  () => props.slide,
  async (next) => {
    if (!next) {
      layers.value[0].slide = null
      layers.value[0].isVideo = false
      layers.value[1].slide = null
      layers.value[1].isVideo = false
      lastFocal.value = {}
      lastDimensions.value = {}
      lastRevisions.value = {}
      return
    }
    // Erstes Bild ohne Überblendung — sonst startet die App mit einem
    // Schwarzbild, das sich langsam aufhellt.
    const isFirst = layers.value[front.value].slide === null
    const back = isFirst ? front.value : 1 - front.value

    layers.value[back] = { slide: next, generation: ++generation, isVideo: !!props.isVideo }
    // Cache auf die aktuell in den beiden Ebenen verwendeten Ids begrenzen.
    const activeIds = new Set([...idsOf(layers.value[0].slide), ...idsOf(layers.value[1].slide)])
    for (const id of Object.keys(lastFocal.value)) {
      if (!activeIds.has(id)) delete lastFocal.value[id]
    }
    for (const id of Object.keys(lastDimensions.value)) {
      if (!activeIds.has(id)) delete lastDimensions.value[id]
    }
    for (const id of Object.keys(lastRevisions.value)) {
      if (!activeIds.has(id)) delete lastRevisions.value[id]
    }
    await nextTick()
    front.value = back
  },
  { immediate: true },
)

watch(
  () => props.isVideo,
  (isVid) => {
    if (isVid) layers.value[front.value].isVideo = true
  },
  { immediate: true },
)

/** Transparentes 1x1-GIF verhindert den verzerrten Android-WebView-Default-Play-Button. */
const TRANSPARENT_POSTER =
  'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'

function onVideoCanPlay(e: Event) {
  const el = e.currentTarget as HTMLVideoElement | null
  if (!el) return
  el.muted = props.muted ?? true
  emitVideoTime(el)
  if (props.playing !== false && !el.ended) {
    void el.play().catch(() => {})
  }
}

function emitVideoTime(el: HTMLVideoElement | null) {
  if (!el) return
  const current = Number.isFinite(el.currentTime) ? el.currentTime : 0
  const duration = Number.isFinite(el.duration) ? el.duration : 0
  emit('videoTime', current, duration)
}

function onVideoTimeUpdate(e: Event) {
  emitVideoTime(e.currentTarget as HTMLVideoElement | null)
}

/** Spielt das aktive Video von vorne ab (E-96). */
function replayVideo() {
  const el = frontVideoElement()
  if (!el) return
  el.currentTime = 0
  el.muted = props.muted ?? true
  emitVideoTime(el)
  void el.play().catch(() => {})
}

defineExpose({ replayVideo })

function idsOf(slide: Slide | null): string[] {
  if (!slide) return []
  return slide.kind === 'single' ? [slide.id] : [slide.left, slide.right]
}
</script>

<template>
  <div ref="stageRef" class="stage">
    <div class="stage-transform" :style="transformStyle">
      <div
        v-for="(layer, index) in layers"
        :key="index"
        class="layer"
        :class="{ visible: index === front && layer.slide }"
        :style="{
          transitionDuration: props.transitionEnabled ? `${props.transitionMs}ms` : '0ms',
        }"
        aria-hidden="true"
      >
        <div v-if="layer.slide" class="frame" :class="{ pair: layer.slide.kind === 'pair' }">
          <template v-for="id in idsOf(layer.slide)" :key="`${layer.generation}-${id}`">
            <video
              v-if="layer.slide.kind === 'single' && (layer.isVideo || (index === front && props.isVideo))"
              ref="videoRefs"
              :data-layer="index"
              class="photo"
              :class="index === front && uncropped ? 'contain' : props.fitMode"
              :src="videoUrl(id)"
              :poster="TRANSPARENT_POSTER"
              :muted="index !== front || (props.muted ?? true)"
              :autoplay="index === front && props.playing !== false"
              playsinline
              preload="auto"
              draggable="false"
              @canplay="index === front && onVideoCanPlay($event)"
              @loadedmetadata="index === front && onVideoTimeUpdate($event)"
              @timeupdate="index === front && onVideoTimeUpdate($event)"
              @ended="index === front && emit('videoEnded')"
              @error="index === front && emit('videoError')"
            />
            <template v-else>
              <img
                v-if="useBlurredBackdrop(layer, index, id)"
                class="photo-backdrop"
                :src="urlFor(id)"
                alt=""
                aria-hidden="true"
                draggable="false"
              />
              <img
                class="photo"
                :class="[
                  effectiveFitMode(layer, index, id),
                  {
                    'over-backdrop': useBlurredBackdrop(layer, index, id),
                    'ken-burns': props.kenBurns && !zoomed && !uncropped,
                    'ken-burns-paused': props.playing === false,
                  },
                ]"
                :style="focalStyle(id, index === front && uncropped)"
                :src="urlFor(id)"
                alt=""
                decoding="async"
                draggable="false"
              />
            </template>
          </template>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.stage {
  position: absolute;
  inset: 0;
  background: var(--ss-bg);
  overflow: hidden;
  pointer-events: none;
  touch-action: none;
}

.stage-transform {
  position: absolute;
  inset: 0;
  transform-origin: center center;
  will-change: transform;
}

.layer {
  position: absolute;
  inset: 0;
  opacity: 0;
  transition-property: opacity;
  transition-timing-function: ease-in-out;
  /* Eigene Compositor-Ebene, damit das Umblenden die GPU nicht zwingt,
     die Textur bei jedem Bild neu hochzuladen. */
  will-change: opacity;
}

.layer.visible {
  opacity: 1;
}

.frame {
  position: absolute;
  inset: 0;
  display: flex;
}

/* Paar-Modus: zwei Hochformatbilder nebeneinander (FA-08). Der schmale Spalt
   trennt sie sichtbar, ohne wie ein Rahmen zu wirken. */
.frame.pair {
  gap: 2px;
}

.frame.pair .photo {
  width: 50%;
  height: 100%;
}

/* Hochkant montiert kehrt sich das um: zwei Querformatfotos übereinander
   (E-26). Welche Bilder überhaupt gepaart werden, entscheidet `playlist.rs` —
   hier steht nur, wie sie liegen.

   Als Seitenverhältnis-Abfrage und nicht über eine Klasse aus der
   Konfiguration: bei `Orientation::Auto` wäre die Einstellung „automatisch"
   und sagte nichts darüber aus, wie das Gerät gerade wirklich liegt. */
@media (orientation: portrait) {
  .frame.pair {
    flex-direction: column;
  }

  .frame.pair .photo {
    width: 100%;
    height: 50%;
  }
}

.photo {
  width: 100%;
  height: 100%;
  display: block;
  user-select: none;
  -webkit-user-drag: none;
}

/* FA-05: beide Modi ohne Verzerrung. */
.photo.contain {
  object-fit: contain;
}

.photo.cover {
  object-fit: cover;
}

/* E-93: Weichgezeichneter, abgedunkelter Hintergrund für Hochkant-/Extremformate. */
.photo-backdrop {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  filter: blur(28px) brightness(0.45);
  transform: scale(1.12);
  pointer-events: none;
  user-select: none;
  -webkit-user-drag: none;
}

.photo.over-backdrop {
  position: relative;
  z-index: 1;
  width: auto;
  height: auto;
  max-width: 100%;
  max-height: 100%;
  margin: auto;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

/* FA-10: langsames Zoomen und Schwenken. Rein über `transform` — kein
   Layout-Reflow, damit NF-16 auch mit Effekt eingehalten bleibt. */
.photo.ken-burns {
  animation: ken-burns 40s ease-out forwards;
  transform-origin: center center;
}

.photo.ken-burns-paused {
  animation-play-state: paused;
}

@keyframes ken-burns {
  from {
    transform: scale(1) translate3d(0, 0, 0);
  }
  to {
    transform: scale(1.08) translate3d(-1.2%, -0.8%, 0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .photo.ken-burns {
    animation: none;
  }
}
</style>
