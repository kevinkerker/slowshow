<script setup lang="ts">
/**
 * Vollbild-Lightbox für den Moment-Streifen (E-95).
 *
 * Randlose Großvorschau mit 1-Finger-Wischen, Links/Rechts-Pfeilen, Tastatur,
 * Positionszähler, kompaktem Filmstreifen, vollständiger Info-Pane (inkl.
 * klickbarem Aufnahmeort → OSM-Karte), Drehen-/Ausblenden-Aktionen und
 * 60-s-Auto-Close.
 */
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { imageUrl, thumbUrl, videoUrl } from '@/lib/api'
import {
  folderNameOf,
  formatClock,
  formatLocation,
  formatTakenAt,
  stripExtension,
} from '@/lib/format'
import { localeTag, type Language } from '@/lib/i18n'
import type { CacheEntry } from '@/lib/types'

const props = defineProps<{
  photos: CacheEntry[]
  initialIndex: number
  sourceNames: Record<string, string>
  revisions: Record<string, number>
  language: Language
}>()

const emit = defineEmits<{
  close: []
  openMap: [entry: CacheEntry]
  rotate: [entry: CacheEntry]
  exclude: [entry: CacheEntry]
}>()

const { t } = useI18n()

const AUTO_CLOSE_MS = 60_000
const SWIPE_THRESHOLD_PX = 40
const TAP_MAX_MOVE_PX = 12

function clampIndex(idx: number, len: number): number {
  if (len <= 0) return 0
  return Math.max(0, Math.min(idx, len - 1))
}

const currentIndex = ref(clampIndex(props.initialIndex, props.photos.length))
const chromeVisible = ref(true)
const thumbRefs = ref<Array<HTMLButtonElement | null>>([])

let closeTimer: ReturnType<typeof setTimeout> | null = null
let activePointerId: number | null = null
let startX = 0
let startY = 0

const current = computed<CacheEntry | null>(() => props.photos[currentIndex.value] ?? null)
const hasPrev = computed(() => currentIndex.value > 0)
const hasNext = computed(() => currentIndex.value < props.photos.length - 1)
const isVideo = computed(() => current.value?.mediaKind === 'video')

const mediaSrc = computed(() => {
  if (!current.value) return ''
  return isVideo.value
    ? videoUrl(current.value.id)
    : imageUrl(current.value.id, props.revisions[current.value.id])
})

const title = computed(() => (current.value ? stripExtension(current.value.fileName) : ''))

const dateTimeText = computed(() => {
  if (current.value?.takenAt == null) return ''
  const loc = localeTag(props.language)
  const d = new Date(current.value.takenAt * 1000)
  const datePart = formatTakenAt(current.value.takenAt, loc)
  const timePart = Number.isNaN(d.getTime()) ? '' : formatClock(d)
  if (!datePart) return timePart
  return timePart ? `${datePart}, ${timePart}` : datePart
})

const folderText = computed(() => {
  if (!current.value) return ''
  return folderNameOf(current.value.relPath, props.sourceNames[current.value.sourceId] ?? '')
})

const locationText = computed(() => {
  if (!current.value?.locationCity) return ''
  return formatLocation(
    current.value.locationCity,
    current.value.locationCountry,
    localeTag(props.language),
  )
})

const hasCoords = computed(
  () => current.value?.latitude != null && current.value?.longitude != null,
)

const counterText = computed(() =>
  t('moment.counter', { current: currentIndex.value + 1, total: props.photos.length }),
)

function resetTimer() {
  if (closeTimer) clearTimeout(closeTimer)
  closeTimer = setTimeout(() => emit('close'), AUTO_CLOSE_MS)
}

function goPrev() {
  resetTimer()
  if (hasPrev.value) currentIndex.value -= 1
}

function goNext() {
  resetTimer()
  if (hasNext.value) currentIndex.value += 1
}

function selectIndex(idx: number) {
  resetTimer()
  currentIndex.value = clampIndex(idx, props.photos.length)
}

function scrollActiveThumb(behavior: ScrollBehavior = 'smooth') {
  void nextTick(() => {
    thumbRefs.value[currentIndex.value]?.scrollIntoView?.({
      behavior,
      inline: 'center',
      block: 'nearest',
    })
  })
}

watch(
  () => props.initialIndex,
  (idx) => {
    currentIndex.value = clampIndex(idx, props.photos.length)
  },
)

watch(
  () => props.photos.length,
  (len) => {
    if (len <= 0) {
      emit('close')
      return
    }
    if (currentIndex.value >= len) {
      currentIndex.value = len - 1
    }
  },
)

watch(currentIndex, () => {
  scrollActiveThumb('smooth')
})

function onStagePointerDown(e: PointerEvent) {
  resetTimer()
  if (activePointerId !== null) {
    activePointerId = null
    return
  }
  activePointerId = e.pointerId
  startX = e.clientX
  startY = e.clientY
}

function onStagePointerUp(e: PointerEvent) {
  resetTimer()
  if (activePointerId !== e.pointerId) return
  const dx = e.clientX - startX
  const dy = e.clientY - startY
  activePointerId = null

  if (Math.abs(dx) >= SWIPE_THRESHOLD_PX && Math.abs(dx) > Math.abs(dy)) {
    if (dx < 0) goNext()
    else goPrev()
    return
  }

  if (Math.abs(dx) < TAP_MAX_MOVE_PX && Math.abs(dy) < TAP_MAX_MOVE_PX) {
    chromeVisible.value = !chromeVisible.value
  }
}

function onStagePointerCancel(e: PointerEvent) {
  if (activePointerId === e.pointerId) activePointerId = null
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.preventDefault()
    emit('close')
  } else if (e.key === 'ArrowLeft') {
    e.preventDefault()
    goPrev()
  } else if (e.key === 'ArrowRight') {
    e.preventDefault()
    goNext()
  }
}

function onOpenMap() {
  if (!current.value || !hasCoords.value) return
  resetTimer()
  emit('openMap', current.value)
}

function onRotate() {
  if (!current.value || isVideo.value) return
  resetTimer()
  emit('rotate', current.value)
}

function onExclude() {
  if (!current.value) return
  resetTimer()
  emit('exclude', current.value)
}

onMounted(() => {
  resetTimer()
  scrollActiveThumb('auto')
  window.addEventListener('keydown', onKeyDown)
})

onUnmounted(() => {
  if (closeTimer) clearTimeout(closeTimer)
  window.removeEventListener('keydown', onKeyDown)
})
</script>

<template>
  <div
    class="preview-lightbox"
    role="dialog"
    aria-modal="true"
    :aria-label="title || t('moment.stripTitle')"
    @pointerdown.stop="onStagePointerDown"
    @pointermove.stop
    @pointerup.stop="onStagePointerUp"
    @pointercancel.stop="onStagePointerCancel"
    @click.stop
  >
    <!-- Vollbild-Medienbühne -->
    <div v-if="current" class="preview-stage">
      <video
        v-if="isVideo"
        :key="current.id"
        :src="mediaSrc"
        class="preview-media"
        controls
        playsinline
        autoplay
        muted
        @pointerdown.stop="resetTimer"
        @pointerup.stop
      />
      <img
        v-else
        :src="mediaSrc"
        :alt="title"
        class="preview-media"
        draggable="false"
      />
    </div>

    <!-- Obere Leiste: Positionszähler + Aktionen -->
    <Transition name="chrome">
      <div
        v-if="chromeVisible"
        class="preview-top"
        @pointerdown.stop="resetTimer"
        @pointerup.stop
      >
        <div class="preview-counter" data-test="counter">{{ counterText }}</div>

        <div class="preview-actions">
          <button
            v-if="current && !isVideo"
            type="button"
            class="icon-btn"
            data-test="rotate"
            :aria-label="t('slideshow.rotateImage')"
            :title="t('slideshow.rotateImage')"
            @click.stop="onRotate"
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
              <path d="M21 12a9 9 0 1 1-2.64-6.36" />
              <path d="M21 3v6h-6" />
            </svg>
          </button>

          <button
            v-if="current"
            type="button"
            class="icon-btn"
            data-test="exclude"
            :aria-label="t('slideshow.excludeImage')"
            :title="t('slideshow.excludeImage')"
            @click.stop="onExclude"
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
              <path d="M17.94 17.94A10.1 10.1 0 0 1 12 20c-7 0-10-8-10-8a18.5 18.5 0 0 1 5.06-5.94M9.9 4.24A9.1 9.1 0 0 1 12 4c7 0 10 8 10 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24" />
              <path d="M2 2 L22 22" />
            </svg>
          </button>

          <button
            type="button"
            class="icon-btn"
            data-test="close"
            :aria-label="t('map.close')"
            :title="t('map.close')"
            @click.stop="emit('close')"
          >
            <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <path d="M5 5 L15 15 M15 5 L5 15" />
            </svg>
          </button>
        </div>
      </div>
    </Transition>

    <!-- Dezente Links-/Rechts-Pfeile mit Rand-Stopp -->
    <Transition name="chrome">
      <button
        v-if="chromeVisible && photos.length > 1"
        type="button"
        class="nav-btn nav-prev"
        data-test="prev"
        :disabled="!hasPrev"
        :aria-label="t('moment.prev')"
        @pointerdown.stop="resetTimer"
        @pointerup.stop
        @click.stop="goPrev"
      >
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M15 6 L9 12 L15 18" />
        </svg>
      </button>
    </Transition>

    <Transition name="chrome">
      <button
        v-if="chromeVisible && photos.length > 1"
        type="button"
        class="nav-btn nav-next"
        data-test="next"
        :disabled="!hasNext"
        :aria-label="t('moment.next')"
        @pointerdown.stop="resetTimer"
        @pointerup.stop
        @click.stop="goNext"
      >
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M9 6 L15 12 L9 18" />
        </svg>
      </button>
    </Transition>

    <!-- Unterer Scrim: Info-Pane + kompakter Filmstreifen -->
    <Transition name="chrome">
      <div
        v-if="chromeVisible && current"
        class="preview-bottom"
        @pointerdown.stop="resetTimer"
        @pointerup.stop
      >
        <div class="preview-info" data-test="info-pane">
          <div class="info-title">{{ title }}</div>
          <div class="info-meta">
            <span v-if="dateTimeText" data-test="meta-date">{{ dateTimeText }}</span>
            <span v-if="dateTimeText && (folderText || locationText)" class="sep"> · </span>
            <span v-if="folderText" data-test="meta-folder">{{ folderText }}</span>
            <span v-if="folderText && locationText" class="sep"> · </span>
            <button
              v-if="locationText && hasCoords"
              type="button"
              class="location-btn"
              data-test="location-btn"
              :aria-label="t('moment.openMap')"
              @click.stop="onOpenMap"
            >
              {{ locationText }}
            </button>
            <span v-else-if="locationText" data-test="location-text">{{ locationText }}</span>
          </div>
        </div>

        <div
          v-if="photos.length > 1"
          class="filmstrip"
          role="listbox"
          :aria-label="t('moment.filmstrip')"
          @scroll.passive="resetTimer"
        >
          <button
            v-for="(photo, i) in photos"
            :key="photo.id"
            :ref="(el) => { thumbRefs[i] = el as HTMLButtonElement | null }"
            type="button"
            role="option"
            class="film-thumb"
            :class="{ active: i === currentIndex }"
            :aria-selected="i === currentIndex"
            :aria-label="photo.fileName"
            @click.stop="selectIndex(i)"
          >
            <img
              :src="thumbUrl(photo.id, revisions[photo.id])"
              :alt="photo.fileName"
              loading="lazy"
              draggable="false"
            />
          </button>
        </div>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.preview-lightbox {
  position: fixed;
  inset: 0;
  z-index: 45;
  background: rgba(6, 6, 8, 0.96);
  color: #f2efe9;
  touch-action: none;
  cursor: default;
  user-select: none;
  overflow: hidden;
}

.preview-stage {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
}

.preview-media {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
}

.preview-top {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 20px 24px 32px;
  background: linear-gradient(to bottom, rgba(6, 6, 8, 0.72), transparent);
  pointer-events: none;
  z-index: 2;
}

.preview-counter {
  pointer-events: auto;
  padding: 6px 14px;
  border-radius: 999px;
  background: rgba(16, 16, 20, 0.64);
  border: 1px solid rgba(255, 255, 255, 0.14);
  font-size: 13px;
  font-weight: 500;
  letter-spacing: 0.08em;
  font-variant-numeric: tabular-nums;
  color: rgba(242, 239, 233, 0.9);
}

.preview-actions {
  pointer-events: auto;
  display: flex;
  align-items: center;
  gap: 10px;
}

.icon-btn {
  width: 44px;
  height: 44px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.18);
  background: rgba(16, 16, 20, 0.72);
  color: #f2efe9;
  cursor: pointer;
  transition: background 0.15s ease, border-color 0.15s ease;
}

.icon-btn:active {
  background: rgba(255, 255, 255, 0.16);
  border-color: var(--ss-accent, #c4a574);
}

.nav-btn {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
  width: 48px;
  height: 48px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  border: 1px solid rgba(255, 255, 255, 0.14);
  background: rgba(16, 16, 20, 0.56);
  color: rgba(242, 239, 233, 0.88);
  cursor: pointer;
  z-index: 2;
  transition: opacity 0.2s ease, background 0.15s ease;
}

.nav-prev {
  left: 18px;
}

.nav-next {
  right: 18px;
}

.nav-btn:active:not(:disabled) {
  background: rgba(255, 255, 255, 0.16);
}

.nav-btn:disabled {
  opacity: 0.2;
  cursor: default;
  pointer-events: none;
}

.preview-bottom {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  padding: 40px 24px 18px;
  background: linear-gradient(to top, rgba(6, 6, 8, 0.88) 0%, rgba(6, 6, 8, 0.55) 65%, transparent 100%);
  z-index: 2;
}

.preview-info {
  max-width: min(860px, 100%);
  text-align: center;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.info-title {
  font-family: var(--ss-font-display, Georgia, serif);
  font-style: italic;
  font-size: 20px;
  line-height: 1.25;
  color: rgba(242, 239, 233, 0.94);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.info-meta {
  font-size: 12px;
  font-weight: 500;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: rgba(242, 239, 233, 0.68);
}

.location-btn {
  display: inline;
  padding: 2px 0;
  margin: 0;
  border: 0;
  background: transparent;
  color: rgba(242, 239, 233, 0.9);
  font: inherit;
  letter-spacing: inherit;
  text-transform: inherit;
  text-decoration: underline;
  text-decoration-color: rgba(242, 239, 233, 0.45);
  text-underline-offset: 4px;
  cursor: pointer;
}

.location-btn:active {
  color: var(--ss-accent, #c4a574);
}

.filmstrip {
  display: flex;
  gap: 8px;
  max-width: 100%;
  overflow-x: auto;
  padding: 2px 4px;
  scrollbar-width: none;
  touch-action: pan-x;
}

.filmstrip::-webkit-scrollbar {
  display: none;
}

.film-thumb {
  width: 64px;
  height: 48px;
  flex-shrink: 0;
  padding: 0;
  border: 2px solid transparent;
  border-radius: 6px;
  overflow: hidden;
  background: #222328;
  opacity: 0.58;
  cursor: pointer;
  transition: opacity 0.15s ease, border-color 0.15s ease, transform 0.15s ease;
}

.film-thumb.active {
  opacity: 1;
  border-color: var(--ss-accent, #c4a574);
  transform: scale(1.04);
}

.film-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.chrome-enter-active,
.chrome-leave-active {
  transition: opacity 0.2s ease;
}

.chrome-enter-from,
.chrome-leave-to {
  opacity: 0;
}
</style>
