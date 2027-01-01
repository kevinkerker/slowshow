<script setup lang="ts">
/**
 * In-App-Ortsmodal mit OpenFreeMap-Vektorkarte und `geo:`-Intent (E-89, E-100).
 *
 * Lädt `maplibre-gl` erst beim Öffnen dynamisch (eigener Lazy-Chunk, 0 KB im
 * Diashow-Startbündel) und rendert OpenFreeMap (`tiles.openfreemap.org`,
 * kommerziell frei ohne API-Key). Ohne Internetverbindung oder WebGL greift
 * der Offline-Fallback mit Koordinaten und dem Button „In Karten-App öffnen“.
 * Kehrt nach 60 s ohne Interaktion automatisch zur Diashow zurück.
 */
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import SsButton from '@/components/SsButton.vue'
import * as api from '@/lib/api'
import { formatCoords, geoUri } from '@/lib/format'
import type { Map as MapLibreMap } from 'maplibre-gl'

const OPENFREEMAP_STYLE = 'https://tiles.openfreemap.org/styles/liberty'

const props = defineProps<{
  label: string
  latitude: number
  longitude: number
}>()

const emit = defineEmits<{ close: [] }>()

const { t } = useI18n()

const AUTO_CLOSE_MS = 60_000
let closeTimer: ReturnType<typeof setTimeout> | null = null
let mapInstance: MapLibreMap | null = null
let disposed = false

const mapContainer = ref<HTMLElement | null>(null)
const online = ref(typeof navigator === 'undefined' ? true : navigator.onLine)
const mapFailed = ref(false)
const openError = ref(false)

const showMap = computed(() => online.value && !mapFailed.value)
const coordsText = computed(() => formatCoords(props.latitude, props.longitude))
const targetUri = computed(() => geoUri(props.latitude, props.longitude, props.label))

function resetAutoClose() {
  if (closeTimer) clearTimeout(closeTimer)
  closeTimer = setTimeout(() => emit('close'), AUTO_CLOSE_MS)
}

function destroyMap() {
  if (mapInstance) {
    mapInstance.remove()
    mapInstance = null
  }
}

async function initMap() {
  destroyMap()
  if (!showMap.value || disposed) return
  await nextTick()
  const el = mapContainer.value
  if (!el || disposed) return

  try {
    const [maplibregl, workerMod] = await Promise.all([
      import('maplibre-gl'),
      import('maplibre-gl/dist/maplibre-gl-worker.mjs?url'),
      import('maplibre-gl/dist/maplibre-gl.css'),
    ])
    if (disposed || !mapContainer.value) return

    maplibregl.setWorkerUrl(workerMod.default)
    const map = new maplibregl.Map({
      container: el,
      style: OPENFREEMAP_STYLE,
      center: [props.longitude, props.latitude],
      zoom: 13,
      attributionControl: false,
    })

    new maplibregl.Marker({ color: '#c4a574' })
      .setLngLat([props.longitude, props.latitude])
      .addTo(map)

    map.on('movestart', resetAutoClose)
    map.on('zoomstart', resetAutoClose)
    map.on('error', (ev: { error?: unknown }) => {
      // Nur bei echtem Style-/Netzwerkfehler vor dem ersten Render in den Fallback
      // wechseln, nicht bei einzelnen fehlenden Kacheln.
      if (!map.isStyleLoaded() && ev?.error && !online.value) {
        mapFailed.value = true
        destroyMap()
      }
    })

    mapInstance = map
  } catch {
    mapFailed.value = true
    destroyMap()
  }
}

async function openInMaps() {
  resetAutoClose()
  openError.value = false
  try {
    const ok = await api.openGeoUri(targetUri.value)
    if (!ok) openError.value = true
  } catch {
    openError.value = true
  }
}

function onOnlineChange() {
  online.value = navigator.onLine
  if (online.value) {
    mapFailed.value = false
    void initMap()
  } else {
    destroyMap()
  }
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.stopImmediatePropagation()
    emit('close')
  }
}

watch(
  () => [props.latitude, props.longitude] as const,
  () => {
    if (mapInstance) {
      mapInstance.jumpTo({ center: [props.longitude, props.latitude], zoom: 13 })
    }
  },
)

onMounted(() => {
  resetAutoClose()
  window.addEventListener('online', onOnlineChange)
  window.addEventListener('offline', onOnlineChange)
  window.addEventListener('keydown', onKeyDown, true)
  void initMap()
})

onUnmounted(() => {
  disposed = true
  destroyMap()
  if (closeTimer) clearTimeout(closeTimer)
  window.removeEventListener('online', onOnlineChange)
  window.removeEventListener('offline', onOnlineChange)
  window.removeEventListener('keydown', onKeyDown, true)
})
</script>

<template>
  <div
    class="map-backdrop"
    role="dialog"
    aria-modal="true"
    :aria-label="label || t('map.title')"
    @pointerdown.stop="resetAutoClose"
    @pointerup.stop
    @click.self="emit('close')"
  >
    <div class="map-card">
      <header class="map-header">
        <div class="map-meta">
          <div class="map-title">{{ label || t('map.title') }}</div>
          <div class="map-coords">{{ coordsText }}</div>
        </div>
        <div class="map-actions">
          <SsButton variant="secondary" @click="openInMaps">
            {{ t('map.openInApp') }}
          </SsButton>
          <button
            type="button"
            class="map-close"
            :aria-label="t('map.close')"
            @click="emit('close')"
          >
            <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <path d="M5 5 L15 15 M15 5 L5 15" />
            </svg>
          </button>
        </div>
      </header>

      <div class="map-body">
        <div v-if="showMap" ref="mapContainer" class="map-canvas" />
        <div v-else class="map-offline">
          <div class="pin-circle" aria-hidden="true">
            <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
              <path d="M12 21s-6-5.33-6-10a6 6 0 1 1 12 0c0 4.67-6 10-6 10z" />
              <circle cx="12" cy="11" r="2.2" />
            </svg>
          </div>
          <p class="offline-title">{{ online ? t('map.loadFailed') : t('map.offline') }}</p>
          <p class="offline-coords">{{ coordsText }}</p>
        </div>
        <p v-if="openError" class="open-error">{{ t('map.noApp') }}</p>
      </div>

      <footer class="map-footer">
        <span>{{ t('map.autoCloseHint') }}</span>
        <span>{{ showMap ? t('map.mapCredit') : t('map.geonamesCredit') }}</span>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.map-backdrop {
  position: fixed;
  inset: 0;
  z-index: 55;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: rgba(8, 8, 10, 0.78);
  backdrop-filter: blur(8px);
}

.map-card {
  width: min(860px, 100%);
  height: min(620px, 86vh);
  display: flex;
  flex-direction: column;
  background: #141416;
  color: #f2efe9;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 16px;
  overflow: hidden;
  box-shadow: 0 24px 64px rgba(0, 0, 0, 0.65);
}

.map-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 18px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.1);
}

.map-meta {
  min-width: 0;
}

.map-title {
  font-size: 17px;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.map-coords {
  font-size: 12px;
  color: rgba(242, 239, 233, 0.62);
  letter-spacing: 0.06em;
  font-variant-numeric: tabular-nums;
  margin-top: 2px;
}

.map-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
}

.map-close {
  width: 40px;
  height: 40px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  background: rgba(255, 255, 255, 0.06);
  color: #f2efe9;
  cursor: pointer;
}

.map-close:active {
  background: rgba(255, 255, 255, 0.16);
}

.map-body {
  flex: 1;
  min-height: 0;
  position: relative;
  background: #1b1c20;
}

.map-canvas {
  width: 100%;
  height: 100%;
}

.map-offline {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px;
  text-align: center;
}

.pin-circle {
  width: 56px;
  height: 56px;
  border-radius: 999px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: rgba(196, 165, 116, 0.14);
  color: var(--ss-accent, #c4a574);
  margin-bottom: 4px;
}

.offline-title {
  font-size: 15px;
  color: rgba(242, 239, 233, 0.85);
  margin: 0;
}

.offline-coords {
  font-size: 13px;
  color: rgba(242, 239, 233, 0.55);
  letter-spacing: 0.06em;
  font-variant-numeric: tabular-nums;
  margin: 0;
}

.open-error {
  position: absolute;
  left: 50%;
  bottom: 12px;
  transform: translateX(-50%);
  padding: 6px 14px;
  border-radius: 999px;
  background: rgba(20, 20, 24, 0.92);
  border: 1px solid rgba(224, 108, 117, 0.5);
  font-size: 12px;
  color: var(--ss-danger, #e06c75);
  margin: 0;
  white-space: nowrap;
}

.map-footer {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  padding: 8px 18px;
  font-size: 11px;
  color: rgba(242, 239, 233, 0.5);
  border-top: 1px solid rgba(255, 255, 255, 0.08);
}
</style>
