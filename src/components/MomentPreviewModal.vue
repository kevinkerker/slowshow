<script setup lang="ts">
/**
 * Kurze Großvorschau eines Nachbarbilds aus dem Moment-Streifen (E-91).
 *
 * Zeigt das gewählte Bild im Overlay, ohne die laufende Diashow umzuschalten,
 * und schließt sich nach 30 s ohne Interaktion automatisch.
 */
import { computed, onMounted, onUnmounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { imageUrl } from '@/lib/api'
import { formatClock, formatTakenAt, stripExtension } from '@/lib/format'
import { localeTag, type Language } from '@/lib/i18n'
import type { CacheEntry } from '@/lib/types'

const props = defineProps<{
  entry: CacheEntry
  language: Language
}>()

const emit = defineEmits<{ close: [] }>()

const { t } = useI18n()

const AUTO_CLOSE_MS = 30_000
let closeTimer: ReturnType<typeof setTimeout> | null = null

const caption = computed(() => {
  const parts: string[] = [stripExtension(props.entry.fileName)]
  if (props.entry.takenAt != null) {
    const loc = localeTag(props.language)
    const d = new Date(props.entry.takenAt * 1000)
    const datePart = formatTakenAt(props.entry.takenAt, loc)
    const timePart = Number.isNaN(d.getTime()) ? '' : formatClock(d)
    if (datePart) parts.push(timePart ? `${datePart}, ${timePart}` : datePart)
  }
  return parts.join(' · ')
})

function resetTimer() {
  if (closeTimer) clearTimeout(closeTimer)
  closeTimer = setTimeout(() => emit('close'), AUTO_CLOSE_MS)
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') emit('close')
}

onMounted(() => {
  resetTimer()
  window.addEventListener('keydown', onKeyDown)
})

onUnmounted(() => {
  if (closeTimer) clearTimeout(closeTimer)
  window.removeEventListener('keydown', onKeyDown)
})
</script>

<template>
  <div
    class="preview-backdrop"
    role="dialog"
    aria-modal="true"
    :aria-label="caption"
    @pointerdown.stop="resetTimer"
    @pointerup.stop
    @click.self="emit('close')"
  >
    <div class="preview-card">
      <button
        type="button"
        class="preview-close"
        :aria-label="t('map.close')"
        @click="emit('close')"
      >
        <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
          <path d="M5 5 L15 15 M15 5 L5 15" />
        </svg>
      </button>
      <img :src="imageUrl(entry.id)" :alt="caption" class="preview-img" draggable="false" />
      <div class="preview-caption">{{ caption }}</div>
    </div>
  </div>
</template>

<style scoped>
.preview-backdrop {
  position: fixed;
  inset: 0;
  z-index: 45;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: rgba(8, 8, 10, 0.84);
  backdrop-filter: blur(8px);
}

.preview-card {
  position: relative;
  max-width: min(92vw, 1040px);
  max-height: 88vh;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}

.preview-close {
  position: absolute;
  top: 10px;
  right: 10px;
  width: 40px;
  height: 40px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.2);
  background: rgba(16, 16, 20, 0.72);
  color: #f2efe9;
  cursor: pointer;
}

.preview-img {
  max-width: 100%;
  max-height: 78vh;
  object-fit: contain;
  border-radius: 12px;
  box-shadow: 0 20px 60px rgba(0, 0, 0, 0.65);
}

.preview-caption {
  font-size: 13px;
  color: rgba(242, 239, 233, 0.78);
  letter-spacing: 0.06em;
  text-align: center;
}
</style>
