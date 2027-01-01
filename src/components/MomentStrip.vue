<script setup lang="ts">
/**
 * Aufklappbarer Moment-Streifen (E-91).
 *
 * Zeigt bis zu 10 chronologisch sortierte Nachbarbilder im eingestellten
 * Zeitfenster rund um das aktuelle Foto. Ein Tipp auf ein Thumbnail öffnet
 * eine Großvorschau im Overlay, ohne die laufende Diashow umzuschalten.
 */
import { useI18n } from 'vue-i18n'
import { thumbUrl } from '@/lib/api'
import { formatClock } from '@/lib/format'
import type { CacheEntry } from '@/lib/types'

defineProps<{
  photos: CacheEntry[]
  currentId: string | null
  revisions?: Record<string, number>
}>()

const emit = defineEmits<{
  preview: [entry: CacheEntry]
  close: []
  interact: []
}>()

const { t } = useI18n()

function timeLabel(takenAt: number | null): string {
  if (takenAt == null) return ''
  const d = new Date(takenAt * 1000)
  return Number.isNaN(d.getTime()) ? '' : formatClock(d)
}
</script>

<template>
  <div
    class="moment-strip"
    role="region"
    :aria-label="t('moment.stripTitle')"
    @pointerdown.stop="emit('interact')"
    @pointerup.stop
    @click.stop
  >
    <div class="moment-head">
      <span class="moment-title">{{ t('moment.stripTitle') }}</span>
      <button
        type="button"
        class="moment-close"
        :aria-label="t('map.close')"
        @click="emit('close')"
      >
        <svg width="16" height="16" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
          <path d="M5 5 L15 15 M15 5 L5 15" />
        </svg>
      </button>
    </div>

    <div class="thumbs" @scroll.passive="emit('interact')">
      <button
        v-for="photo in photos"
        :key="photo.id"
        type="button"
        class="thumb-btn"
        :class="{ current: photo.id === currentId }"
        @click="emit('preview', photo)"
      >
        <img :src="thumbUrl(photo.id, revisions?.[photo.id])" :alt="photo.fileName" loading="lazy" draggable="false" />
        <span v-if="timeLabel(photo.takenAt)" class="thumb-time">
          {{ timeLabel(photo.takenAt) }}
        </span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.moment-strip {
  position: absolute;
  left: 50%;
  bottom: 24px;
  transform: translateX(-50%);
  z-index: 25;
  max-width: min(760px, calc(100% - 48px));
  padding: 10px 14px 12px;
  border-radius: 16px;
  background: rgba(16, 16, 20, 0.86);
  backdrop-filter: blur(12px);
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 16px 40px rgba(0, 0, 0, 0.55);
  color: #f2efe9;
}

.moment-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 8px;
}

.moment-title {
  font-size: 11px;
  font-weight: 500;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: rgba(242, 239, 233, 0.72);
}

.moment-close {
  width: 28px;
  height: 28px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  border: 0;
  background: rgba(255, 255, 255, 0.08);
  color: #f2efe9;
  cursor: pointer;
}

.thumbs {
  display: flex;
  gap: 8px;
  overflow-x: auto;
  padding-bottom: 2px;
  scrollbar-width: none;
}

.thumbs::-webkit-scrollbar {
  display: none;
}

.thumb-btn {
  position: relative;
  width: 84px;
  height: 62px;
  flex-shrink: 0;
  padding: 0;
  border: 2px solid transparent;
  border-radius: 8px;
  overflow: hidden;
  background: #222328;
  cursor: pointer;
}

.thumb-btn.current {
  border-color: var(--ss-accent, #c4a574);
}

.thumb-btn img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.thumb-time {
  position: absolute;
  right: 4px;
  bottom: 3px;
  padding: 1px 4px;
  border-radius: 4px;
  background: rgba(0, 0, 0, 0.65);
  font-size: 10px;
  color: rgba(242, 239, 233, 0.9);
  font-variant-numeric: tabular-nums;
}
</style>
