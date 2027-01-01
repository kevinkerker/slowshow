<script setup lang="ts">
/**
 * Uhrzeit und Datum unten links (FA-07, Artboard „Diashow").
 *
 * Beide Zeilen sind einzeln abschaltbar; die Gruppe wandert langsam gegen das
 * Einbrennen (NF-07). Die Uhr steht wahlweise als Ziffern oder als Zeiger
 * (E-20) — der Nachtmodus wird getrennt eingestellt.
 */
import { computed, toRef } from 'vue'
import AnalogClock from './AnalogClock.vue'
import { useNow } from '@/composables/useNow'
import { usePixelShift } from '@/composables/usePixelShift'
import { formatClock, formatDateLine } from '@/lib/format'
import { localeTag } from '@/lib/i18n'
import type { Language } from '@/lib/i18n'
import type { ClockStyle, OverlayScale, OverlayZone } from '@/lib/types'

const props = defineProps<{
  showClock: boolean
  showDate: boolean
  clockStyle: ClockStyle
  zone?: OverlayZone
  scale?: OverlayScale
  pixelShift: boolean
  language: Language
}>()

const zoneClass = computed(() => `zone-${props.zone ?? 'bottomLeft'}`)
const scaleClass = computed(() => `scale-${props.scale ?? 'medium'}`)

const now = useNow()
const { transform } = usePixelShift(toRef(props, 'pixelShift'))

const time = computed(() => formatClock(now.value))
const date = computed(() => formatDateLine(now.value, localeTag(props.language)))
</script>

<template>
  <div v-if="showClock || showDate" class="clock" :class="[zoneClass, scaleClass]" :style="{ transform }">
    <template v-if="showClock">
      <div v-if="clockStyle === 'analog'" class="dial">
        <AnalogClock :date="now" />
      </div>
      <div v-else class="time">{{ time }}</div>
    </template>
    <div v-if="showDate" class="date">{{ date }}</div>
  </div>
</template>

<style scoped>
.clock {
  --ov-scale: 1;
  position: absolute;
  display: flex;
  flex-direction: column;
  gap: 6px;
  /* Langsam genug, dass die Verschiebung nicht als Bewegung auffällt. */
  transition: transform 4s ease-in-out;
  pointer-events: none;
}

.scale-small { --ov-scale: 0.8; }
.scale-medium { --ov-scale: 1; }
.scale-large { --ov-scale: 1.3; }

.zone-topLeft {
  top: 48px;
  left: var(--ss-overlay-inset);
  align-items: flex-start;
  text-align: left;
}

.zone-topCenter {
  top: 48px;
  left: var(--ss-overlay-inset);
  right: var(--ss-overlay-inset);
  align-items: center;
  text-align: center;
}

.zone-topRight {
  top: 48px;
  right: var(--ss-overlay-inset);
  align-items: flex-end;
  text-align: right;
}

.zone-bottomLeft {
  bottom: 48px;
  left: var(--ss-overlay-inset);
  align-items: flex-start;
  text-align: left;
}

.zone-bottomCenter {
  bottom: 48px;
  left: var(--ss-overlay-inset);
  right: var(--ss-overlay-inset);
  align-items: center;
  text-align: center;
}

.zone-bottomRight {
  bottom: 48px;
  right: var(--ss-overlay-inset);
  align-items: flex-end;
  text-align: right;
}

.time {
  /* 92 px, bei ≤ 900 px Breite 64 px — beides im Token (E-60), skaliert nach E-90. */
  font-size: calc(var(--ss-fs-clock) * var(--ov-scale));
  font-weight: 400;
  line-height: 1;
  color: var(--ss-text);
  letter-spacing: -0.01em;
  /* Ohne Tabellenziffern springt die Uhr bei jedem Minutenwechsel in der
     Breite — auf einem Bild, das 30 Sekunden stillsteht, sehr auffällig. */
  font-variant-numeric: tabular-nums;
  text-shadow: 0 1px 24px rgba(0, 0, 0, 0.45);
}

/* Die Analoguhr braucht mehr Fläche als die Textzeile, sonst ist der
   Strichindex nicht mehr zu erkennen. Der Schlagschatten entspricht dem
   `text-shadow` der Ziffern — über einem hellen Foto wäre sie sonst weg. */
.dial {
  width: calc(150px * var(--ov-scale));
  height: calc(150px * var(--ov-scale));
  margin-bottom: 10px;
  color: var(--ss-text);
  filter: drop-shadow(0 1px 16px rgba(0, 0, 0, 0.5));
}

.date {
  font-size: calc(var(--ss-fs-date) * var(--ov-scale));
  font-weight: 500;
  color: rgba(242, 239, 233, 0.72);
  letter-spacing: 0.22em;
  text-transform: uppercase;
  text-shadow: 0 1px 16px rgba(0, 0, 0, 0.45);
}

@media (max-width: 900px) {
  .dial {
    width: calc(112px * var(--ov-scale));
    height: calc(112px * var(--ov-scale));
  }

  .date {
    font-size: calc(13px * var(--ov-scale));
  }
}

/* Flache Ansichten (Smartphone quer, ~390 px hoch): die Uhr darf nicht
   ein Drittel des Bildes einnehmen. */
@media (max-height: 520px) {
  .zone-bottomLeft,
  .zone-bottomCenter,
  .zone-bottomRight {
    bottom: 28px;
  }

  .zone-topLeft,
  .zone-topCenter,
  .zone-topRight {
    top: 28px;
  }

  .time {
    font-size: calc(48px * var(--ov-scale));
  }

  .dial {
    width: calc(84px * var(--ov-scale));
    height: calc(84px * var(--ov-scale));
    margin-bottom: 6px;
  }
}
</style>
