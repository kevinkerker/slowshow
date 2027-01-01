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
import { computed, nextTick, ref, watch } from 'vue'
import { stageUrl } from '@/lib/api'
import type { StageTransform } from '@/composables/useGestures'
import type { FitMode, LiveFrame, Slide } from '@/lib/types'

const props = defineProps<{
  slide: Slide | null
  fitMode: FitMode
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
}>()

const videoRefs = ref<HTMLVideoElement[]>([])

watch(
  [() => props.playing, videoRefs],
  () => {
    for (const el of videoRefs.value) {
      if (props.playing === false) el.pause()
      else void el.play().catch(() => {})
    }
  },
  { flush: 'post' },
)

const zoomed = computed(() => (props.stageTransform?.scale ?? 1) > 1.001)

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
}

const layers = ref<[Layer, Layer]>([
  { slide: null, generation: 0 },
  { slide: null, generation: 0 },
])
const front = ref(0)
let generation = 0

/** Merkt sich die letzten Fokuspunkte der aktiven Ebenen, damit beim
 * Ueberblenden das ausblendende Bild nicht kurz zur Mitte springt (E-92). */
const lastFocal = ref<Record<string, { x: number; y: number }>>({})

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

function focalStyle(id: string) {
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
      layers.value[1].slide = null
      lastFocal.value = {}
      return
    }
    // Erstes Bild ohne Überblendung — sonst startet die App mit einem
    // Schwarzbild, das sich langsam aufhellt.
    const isFirst = layers.value[front.value].slide === null
    const back = isFirst ? front.value : 1 - front.value

    layers.value[back] = { slide: next, generation: ++generation }
    // Cache auf die aktuell in den beiden Ebenen verwendeten Ids begrenzen.
    const activeIds = new Set([...idsOf(layers.value[0].slide), ...idsOf(layers.value[1].slide)])
    for (const id of Object.keys(lastFocal.value)) {
      if (!activeIds.has(id)) delete lastFocal.value[id]
    }
    await nextTick()
    front.value = back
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
  if (props.playing !== false) {
    void el.play().catch(() => {})
  }
}

function idsOf(slide: Slide | null): string[] {
  if (!slide) return []
  return slide.kind === 'single' ? [slide.id] : [slide.left, slide.right]
}
</script>

<template>
  <div class="stage">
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
              v-if="index === front && layer.slide.kind === 'single' && props.isVideo"
              ref="videoRefs"
              class="photo"
              :class="props.fitMode"
              :src="stageUrl(id, props.liveFrame)"
              :poster="TRANSPARENT_POSTER"
              :muted="props.muted ?? true"
              autoplay
              playsinline
              preload="auto"
              draggable="false"
              @canplay="onVideoCanPlay"
              @ended="emit('videoEnded')"
              @error="emit('videoError')"
            />
            <img
              v-else
              class="photo"
              :class="[props.fitMode, { 'ken-burns': props.kenBurns && !zoomed }]"
              :style="focalStyle(id)"
              :src="stageUrl(id, props.liveFrame)"
              alt=""
              decoding="async"
              draggable="false"
            />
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

/* FA-10: langsames Zoomen und Schwenken. Rein über `transform` — kein
   Layout-Reflow, damit NF-16 auch mit Effekt eingehalten bleibt. */
.photo.ken-burns {
  animation: ken-burns 40s ease-out forwards;
  transform-origin: center center;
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
