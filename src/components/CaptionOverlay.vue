<script setup lang="ts">
/**
 * Bildunterschrift unten rechts (FA-07, Artboard „Diashow").
 *
 * Dateiname in Cormorant Garamond kursiv, darunter Aufnahmedatum, Ort und
 * Ordner in Versalien — alle einzeln schaltbar (E-87, E-89). Ein Tipp auf den
 * Ort öffnet das In-App-Kartenmodal.
 */
import { computed, toRef } from 'vue'
import { usePixelShift } from '@/composables/usePixelShift'
import { folderNameOf, formatLocation, formatTakenAt, stripExtension } from '@/lib/format'
import { localeTag, type Language } from '@/lib/i18n'
import type { CacheEntry, OverlayScale, OverlayZone } from '@/lib/types'

const props = defineProps<{
  entry: CacheEntry | null
  sourceName: string
  showFileName: boolean
  showTakenAt: boolean
  showFolderName: boolean
  showLocation?: boolean
  zone?: OverlayZone
  scale?: OverlayScale
  pixelShift: boolean
  language: Language
}>()

const zoneClass = computed(() => `zone-${props.zone ?? 'bottomRight'}`)
const scaleClass = computed(() => `scale-${props.scale ?? 'medium'}`)

const emit = defineEmits<{ openMap: [] }>()

const { transform } = usePixelShift(toRef(props, 'pixelShift'))

const title = computed(() =>
  props.showFileName && props.entry ? stripExtension(props.entry.fileName) : '',
)

const takenText = computed(() => {
  if (!props.showTakenAt || props.entry?.takenAt == null) return ''
  return formatTakenAt(props.entry.takenAt, localeTag(props.language))
})

const locationText = computed(() => {
  if (!props.showLocation || !props.entry) return ''
  return formatLocation(
    props.entry.locationCity,
    props.entry.locationCountry,
    localeTag(props.language),
  )
})

const hasCoords = computed(
  () => props.entry?.latitude != null && props.entry?.longitude != null,
)

const folderText = computed(() => {
  if (!props.showFolderName || !props.entry) return ''
  return folderNameOf(props.entry.relPath, props.sourceName)
})

const hasMeta = computed(
  () => takenText.value !== '' || locationText.value !== '' || folderText.value !== '',
)

const visible = computed(() => title.value !== '' || hasMeta.value)
</script>

<template>
  <div v-if="visible" class="caption" :class="[zoneClass, scaleClass]" :style="{ transform }">
    <div v-if="title" class="title">{{ title }}</div>
    <div v-if="hasMeta" class="meta">
      <span v-if="takenText">{{ takenText }}</span>
      <span v-if="takenText && (locationText || folderText)" class="sep"> · </span>
      <button
        v-if="locationText && hasCoords"
        type="button"
        class="location-btn"
        @pointerdown.stop
        @pointerup.stop
        @click.stop="emit('openMap')"
      >
        {{ locationText }}
      </button>
      <span v-else-if="locationText">{{ locationText }}</span>
      <span v-if="locationText && folderText" class="sep"> · </span>
      <span v-if="folderText">{{ folderText }}</span>
    </div>
  </div>
</template>

<style scoped>
.caption {
  --ov-scale: 1;
  position: absolute;
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-width: 45%;
  transition: transform 4s ease-in-out;
  pointer-events: none;
}

.scale-small { --ov-scale: 0.8; }
.scale-medium { --ov-scale: 1; }
.scale-large { --ov-scale: 1.3; }

.zone-topLeft {
  top: 52px;
  left: var(--ss-overlay-inset);
  align-items: flex-start;
  text-align: left;
}

.zone-topCenter {
  top: 52px;
  left: var(--ss-overlay-inset);
  right: var(--ss-overlay-inset);
  max-width: none;
  align-items: center;
  text-align: center;
}

.zone-topRight {
  top: 52px;
  right: var(--ss-overlay-inset);
  align-items: flex-end;
  text-align: right;
}

.zone-bottomLeft {
  bottom: 52px;
  left: var(--ss-overlay-inset);
  align-items: flex-start;
  text-align: left;
}

.zone-bottomCenter {
  bottom: 52px;
  left: var(--ss-overlay-inset);
  right: var(--ss-overlay-inset);
  max-width: none;
  align-items: center;
  text-align: center;
}

.zone-bottomRight {
  bottom: 52px;
  right: var(--ss-overlay-inset);
  align-items: flex-end;
  text-align: right;
}

.title {
  font-family: var(--ss-font-display);
  font-style: italic;
  font-size: calc(var(--ss-fs-caption) * var(--ov-scale));
  line-height: 1.2;
  color: rgba(242, 239, 233, 0.85);
  text-shadow: 0 1px 16px rgba(0, 0, 0, 0.5);
  /* Lange Dateinamen dürfen nicht über den halben Schirm laufen. */
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}

.meta {
  font-size: calc(var(--ss-fs-s) * var(--ov-scale));
  font-weight: 500;
  color: rgba(242, 239, 233, 0.55);
  letter-spacing: 0.18em;
  text-transform: uppercase;
  text-shadow: 0 1px 12px rgba(0, 0, 0, 0.5);
}

.location-btn {
  pointer-events: auto;
  display: inline;
  padding: 2px 0;
  margin: 0;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  letter-spacing: inherit;
  text-transform: inherit;
  text-shadow: inherit;
  text-decoration: underline;
  text-decoration-color: rgba(242, 239, 233, 0.35);
  text-underline-offset: 4px;
  cursor: pointer;
}

.location-btn:active {
  color: rgba(242, 239, 233, 0.92);
}

@media (max-width: 900px) {
  .title {
    font-size: calc(19px * var(--ov-scale));
  }
}
</style>
