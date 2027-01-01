<script setup lang="ts">
/**
 * Orts-Modal für EXIF-GPS-Koordinaten (E-89, E-100).
 *
 * Zeigt Ort und Koordinaten komplett offline an und bietet einen Button
 * „In Karten-App öffnen“ (Android `geo:`-Intent). Kein externes OSM-Embed mehr
 * (E-100: kein Tile-Policy-Risiko, keine externe CSP-Ausnahme). Kehrt nach
 * 60 s ohne Interaktion automatisch zur Diashow zurück.
 */
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import SsButton from '@/components/SsButton.vue'
import * as api from '@/lib/api'
import { formatCoords, geoUri } from '@/lib/format'

const props = defineProps<{
  label: string
  latitude: number
  longitude: number
}>()

const emit = defineEmits<{ close: [] }>()

const { t } = useI18n()

const AUTO_CLOSE_MS = 60_000
let closeTimer: ReturnType<typeof setTimeout> | null = null
const openError = ref(false)

const coordsText = computed(() => formatCoords(props.latitude, props.longitude))
const targetUri = computed(() => geoUri(props.latitude, props.longitude, props.label))

function resetAutoClose() {
  if (closeTimer) clearTimeout(closeTimer)
  closeTimer = setTimeout(() => emit('close'), AUTO_CLOSE_MS)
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

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.stopImmediatePropagation()
    emit('close')
  }
}

onMounted(() => {
  resetAutoClose()
  window.addEventListener('keydown', onKeyDown, true)
})

onUnmounted(() => {
  if (closeTimer) clearTimeout(closeTimer)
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
      </header>

      <div class="map-body">
        <div class="pin-circle" aria-hidden="true">
          <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 21s-6-5.33-6-10a6 6 0 1 1 12 0c0 4.67-6 10-6 10z" />
            <circle cx="12" cy="11" r="2.2" />
          </svg>
        </div>
        <p class="body-place">{{ label || t('map.title') }}</p>
        <p class="body-coords">{{ coordsText }}</p>

        <SsButton variant="primary" class="open-btn" @click="openInMaps">
          {{ t('map.openInApp') }}
        </SsButton>
        <p v-if="openError" class="open-error">{{ t('map.noApp') }}</p>
      </div>

      <footer class="map-footer">
        <span>{{ t('map.autoCloseHint') }}</span>
        <span>{{ t('map.geonamesCredit') }}</span>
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
  width: min(460px, 100%);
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
  padding: 14px 18px;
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
  margin-top: 2px;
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
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 28px 24px;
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

.body-place {
  font-size: 18px;
  font-weight: 500;
  margin: 0;
}

.body-coords {
  font-size: 13px;
  color: rgba(242, 239, 233, 0.62);
  letter-spacing: 0.06em;
  font-variant-numeric: tabular-nums;
  margin: 0 0 8px;
}

.open-btn {
  min-width: 210px;
}

.open-error {
  font-size: 12px;
  color: var(--ss-danger, #e06c75);
  margin: 4px 0 0;
}

.map-footer {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 18px;
  font-size: 11px;
  color: rgba(242, 239, 233, 0.5);
  border-top: 1px solid rgba(255, 255, 255, 0.08);
}
</style>
