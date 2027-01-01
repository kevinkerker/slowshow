<script setup lang="ts">
/**
 * 6-Zonen-Snap-Canvas für Overlay-Layout und Größenstufen (E-90).
 *
 * Zeigt eine dunkle 16:10-Rahmenvorschau mit 6 Einrastzonen (oben/unten ×
 * links/mitte/rechts). Die beiden Gruppen „Uhr & Datum“ und „Bildinfos“
 * lassen sich per Pointer-Drag-&-Drop (touch- und mausfähig) oder per
 * Tipp-Auswahl in jede Zone setzen; belegt die andere Gruppe die Zielzone,
 * tauschen beide automatisch.
 */
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { OverlayScale, OverlayZone } from '@/lib/types'

type BlockKind = 'clock' | 'caption'

const ZONES: OverlayZone[] = [
  'topLeft',
  'topCenter',
  'topRight',
  'bottomLeft',
  'bottomCenter',
  'bottomRight',
]

const SCALES: OverlayScale[] = ['small', 'medium', 'large']

const props = defineProps<{
  clockZone: OverlayZone
  captionZone: OverlayZone
  clockScale: OverlayScale
  captionScale: OverlayScale
}>()

const emit = defineEmits<{
  updateZones: [clockZone: OverlayZone, captionZone: OverlayZone]
  'update:clockScale': [scale: OverlayScale]
  'update:captionScale': [scale: OverlayScale]
}>()

const { t } = useI18n()

const selected = ref<BlockKind | null>(null)
const dragging = ref<BlockKind | null>(null)
const hoverZone = ref<OverlayZone | null>(null)
const zoneEls = ref<Partial<Record<OverlayZone, HTMLElement>>>({})

function setZoneEl(zone: OverlayZone, el: unknown) {
  if (el instanceof HTMLElement) {
    zoneEls.value[zone] = el
  }
}

function blockAt(zone: OverlayZone): BlockKind | null {
  if (props.clockZone === zone) return 'clock'
  if (props.captionZone === zone) return 'caption'
  return null
}

/** Verschiebt einen Block in `target` und tauscht bei Kollision automatisch (E-90). */
function placeBlock(block: BlockKind, target: OverlayZone) {
  if (block === 'clock') {
    if (props.clockZone === target) return
    const nextCaption = props.captionZone === target ? props.clockZone : props.captionZone
    emit('updateZones', target, nextCaption)
  } else {
    if (props.captionZone === target) return
    const nextClock = props.clockZone === target ? props.captionZone : props.clockZone
    emit('updateZones', nextClock, target)
  }
}

function zoneAtPoint(x: number, y: number): OverlayZone | null {
  for (const z of ZONES) {
    const el = zoneEls.value[z]
    if (!el) continue
    const r = el.getBoundingClientRect()
    if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) {
      return z
    }
  }
  return null
}

let dragStartX = 0
let dragStartY = 0
let dragged = false

function onChipPointerDown(block: BlockKind, e: PointerEvent) {
  if (e.button !== 0 && e.pointerType === 'mouse') return
  dragging.value = block
  dragStartX = e.clientX
  dragStartY = e.clientY
  dragged = false
  hoverZone.value = block === 'clock' ? props.clockZone : props.captionZone
  ;(e.currentTarget as HTMLElement | null)?.setPointerCapture?.(e.pointerId)
}

function onChipPointerMove(e: PointerEvent) {
  if (!dragging.value) return
  if (Math.hypot(e.clientX - dragStartX, e.clientY - dragStartY) > 6) {
    dragged = true
  }
  if (dragged) {
    hoverZone.value = zoneAtPoint(e.clientX, e.clientY)
  }
}

function onChipPointerUp(block: BlockKind, e: PointerEvent) {
  if (dragging.value !== block) return
  const target = dragged ? zoneAtPoint(e.clientX, e.clientY) : null
  dragging.value = null
  hoverZone.value = null
  if (dragged && target) {
    placeBlock(block, target)
    selected.value = null
  } else {
    selected.value = selected.value === block ? null : block
  }
}

function onZoneClick(zone: OverlayZone) {
  if (!selected.value) return
  placeBlock(selected.value, zone)
  selected.value = null
}

function scaleClass(scale: OverlayScale): string {
  return `preview-${scale}`
}
</script>

<template>
  <div class="layout-editor">
    <div class="frame" role="group" :aria-label="t('show.overlayLayout')">
      <button
        v-for="zone in ZONES"
        :key="zone"
        :ref="(el) => setZoneEl(zone, el)"
        type="button"
        class="zone"
        :class="[
          `z-${zone}`,
          {
            target: hoverZone === zone || (selected !== null && blockAt(zone) !== selected),
            occupied: blockAt(zone) !== null,
          },
        ]"
        :data-zone="zone"
        @click="onZoneClick(zone)"
      >
        <div
          v-if="blockAt(zone) === 'clock'"
          class="chip chip-clock"
          :class="[scaleClass(clockScale), { active: selected === 'clock' || dragging === 'clock' }]"
          data-block="clock"
          @pointerdown.stop="onChipPointerDown('clock', $event)"
          @pointermove.stop="onChipPointerMove"
          @pointerup.stop="onChipPointerUp('clock', $event)"
          @pointercancel="dragging = null; hoverZone = null"
          @click.stop
        >
          <span class="chip-time">21:47</span>
          <span class="chip-sub">{{ t('overlayBlock.clock') }}</span>
        </div>

        <div
          v-else-if="blockAt(zone) === 'caption'"
          class="chip chip-caption"
          :class="[scaleClass(captionScale), { active: selected === 'caption' || dragging === 'caption' }]"
          data-block="caption"
          @pointerdown.stop="onChipPointerDown('caption', $event)"
          @pointermove.stop="onChipPointerMove"
          @pointerup.stop="onChipPointerUp('caption', $event)"
          @pointercancel="dragging = null; hoverZone = null"
          @click.stop
        >
          <span class="chip-title">Nordsee</span>
          <span class="chip-sub">{{ t('overlayBlock.caption') }}</span>
        </div>

        <span v-else class="dot" aria-hidden="true" />
      </button>
    </div>

    <div class="scales">
      <div class="scale-row">
        <span class="scale-label">{{ t('show.clockScale') }}</span>
        <div class="ss-segmented">
          <button
            v-for="s in SCALES"
            :key="s"
            type="button"
            class="ss-segment"
            :class="{ active: clockScale === s }"
            @click="emit('update:clockScale', s)"
          >
            {{ t(`overlayScale.${s}`) }}
          </button>
        </div>
      </div>

      <div class="scale-row">
        <span class="scale-label">{{ t('show.captionScale') }}</span>
        <div class="ss-segmented">
          <button
            v-for="s in SCALES"
            :key="s"
            type="button"
            class="ss-segment"
            :class="{ active: captionScale === s }"
            @click="emit('update:captionScale', s)"
          >
            {{ t(`overlayScale.${s}`) }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.layout-editor {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 12px 0 8px;
}

.frame {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  grid-template-rows: repeat(2, 1fr);
  gap: 8px;
  aspect-ratio: 16 / 9;
  max-width: 520px;
  width: 100%;
  padding: 12px;
  border-radius: var(--ss-radius-md);
  background: linear-gradient(155deg, #25272d 0%, #15161a 55%, #0e0f12 100%);
  border: 1px solid var(--ss-border);
  touch-action: none;
  user-select: none;
}

.zone {
  display: flex;
  padding: 6px;
  border-radius: var(--ss-radius-sm);
  border: 1px dashed rgba(255, 255, 255, 0.14);
  background: rgba(255, 255, 255, 0.02);
  cursor: pointer;
  transition: border-color 140ms ease, background 140ms ease;
}

.zone.target {
  border-color: var(--ss-accent);
  background: rgba(196, 165, 116, 0.12);
}

.z-topLeft { align-items: flex-start; justify-content: flex-start; }
.z-topCenter { align-items: flex-start; justify-content: center; }
.z-topRight { align-items: flex-start; justify-content: flex-end; }
.z-bottomLeft { align-items: flex-end; justify-content: flex-start; }
.z-bottomCenter { align-items: flex-end; justify-content: center; }
.z-bottomRight { align-items: flex-end; justify-content: flex-end; }

.dot {
  width: 6px;
  height: 6px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.18);
  margin: auto;
}

.chip {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px 10px;
  border-radius: 8px;
  background: rgba(255, 255, 255, 0.1);
  border: 1px solid rgba(255, 255, 255, 0.2);
  color: #f2efe9;
  cursor: grab;
  touch-action: none;
  transition: transform 140ms ease, border-color 140ms ease, background 140ms ease;
}

.chip.active {
  border-color: var(--ss-accent);
  background: rgba(196, 165, 116, 0.25);
  cursor: grabbing;
}

.chip-time {
  font-size: 18px;
  line-height: 1;
  font-variant-numeric: tabular-nums;
}

.chip-title {
  font-family: var(--ss-font-display);
  font-style: italic;
  font-size: 15px;
  line-height: 1.1;
}

.chip-sub {
  font-size: 9px;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: rgba(242, 239, 233, 0.7);
}

.preview-small { transform: scale(0.85); }
.preview-medium { transform: scale(1); }
.preview-large { transform: scale(1.12); }

.scales {
  display: flex;
  flex-direction: column;
  gap: 10px;
  max-width: 520px;
}

.scale-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.scale-label {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-muted);
}
</style>
