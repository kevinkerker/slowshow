<script setup lang="ts">
/**
 * In-App-Kartenmodal für EXIF-GPS-Koordinaten (E-89).
 *
 * Zeigt den Aufnahmeort als OpenStreetMap-Embed mit Pin, ohne Slowshow zu
 * verlassen, und kehrt nach 60 s ohne Interaktion automatisch zur Diashow
 * zurück. Ohne Internetverbindung werden Koordinaten und ein Hinweis gezeigt.
 */
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatCoords, osmEmbedUrl } from '@/lib/format'

const props = defineProps<{
  label: string
  latitude: number
  longitude: number
}>()

const emit = defineEmits<{ close: [] }>()

const { t } = useI18n()

const AUTO_CLOSE_MS = 60_000
const online = ref(typeof navigator === 'undefined' ? true : navigator.onLine)
let closeTimer: ReturnType<typeof setTimeout> | null = null

const embedUrl = computed(() => osmEmbedUrl(props.latitude, props.longitude))
const coordsText = computed(() => formatCoords(props.latitude, props.longitude))

function resetAutoClose() {
  if (closeTimer) clearTimeout(closeTimer)
  closeTimer = setTimeout(() => emit('close'), AUTO_CLOSE_MS)
}

function onOnlineChange() {
  online.value = navigator.onLine
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.stopImmediatePropagation()
    emit('close')
  }
}

onMounted(() => {
  resetAutoClose()
  window.addEventListener('online', onOnlineChange)
  window.addEventListener('offline', onOnlineChange)
  window.addEventListener('keydown', onKeyDown, true)
})

onUnmounted(() => {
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
        <iframe
          v-if="online"
          :src="embedUrl"
          :title="label || t('map.title')"
          class="map-frame"
          loading="eager"
          referrerpolicy="no-referrer"
        />
        <div v-else class="map-offline">
          <p class="offline-title">{{ t('map.offline') }}</p>
          <p class="offline-coords">{{ coordsText }}</p>
        </div>
      </div>

      <footer class="map-footer">
        <span>{{ t('map.autoCloseHint') }}</span>
        <span>© OpenStreetMap</span>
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
  flex: 1;
  min-height: 0;
  position: relative;
  background: #1b1c20;
}

.map-frame {
  width: 100%;
  height: 100%;
  border: 0;
  display: block;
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

.offline-title {
  font-size: 15px;
  color: rgba(242, 239, 233, 0.85);
}

.offline-coords {
  font-size: 13px;
  color: rgba(242, 239, 233, 0.55);
  letter-spacing: 0.06em;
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
