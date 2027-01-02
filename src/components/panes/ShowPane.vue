<script setup lang="ts">
/**
 * Einstellungen der Diashow: Takt, Reihenfolge, Darstellung, Einblendungen
 * (FA-02, FA-03, FA-05 bis FA-08, FA-10, FA-30, NF-07).
 */
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import SettingRow from '../SettingRow.vue'
import OverlayLayoutEditor from '../OverlayLayoutEditor.vue'
import SsButton from '../SsButton.vue'
import SsFeedback from '../SsFeedback.vue'
import ToggleSwitch from '../ToggleSwitch.vue'
import { confirmAction } from '@/composables/useConfirm'
import { useFeedback } from '@/composables/useFeedback'
import { useConfigStore } from '@/stores/config'
import * as api from '@/lib/api'
import type { FilterFacets, PlaybackStats, TimeFilter } from '@/lib/types'
import { formatInterval, formatRelativeTime } from '@/lib/format'
import type {
  ClockStyle,
  FitMode,
  MomentWindow,
  Orientation,
  OverlayVisibility,
  PlayOrder,
  PortraitMode,
} from '@/lib/types'

const OVERLAY_MODES: OverlayVisibility[] = ['off', 'onTap', 'on']
const PORTRAIT_MODES: PortraitMode[] = ['pair', 'blur', 'fill']
const MOMENT_WINDOWS: MomentWindow[] = ['min15', 'hour1', 'hour6', 'sameDay']
const MOMENT_LIMITS = [10, 30, 50] as const
const VIDEO_SIZE_OPTIONS = [25, 50, 100, 250, 500].map((mb) => mb * 1024 * 1024)

const { t } = useI18n()
const store = useConfigStore()

const cfg = computed(() => store.config)

// ── Durchlauf und Statistik (Wartung F1–F3, E-31) ───────────────────────────
// Nach E-31 kein eigener Navigationsbereich: die Zahlen stehen dort, wo die
// Wiedergabe eingestellt wird — wer sich fragt, warum ein Bild nicht kommt,
// sucht hier und nicht unter „System".
const stats = ref<PlaybackStats | null>(null)
const statsBusy = ref(false)

// Je Knopf eine Rückmeldung, direkt daneben (E-62). Vorher stand beides als
// Zeile unter dem Abschnitt, in Messing statt nach der gemeinsamen Regel.
const restartFeedback = useFeedback()
const resetFeedback = useFeedback()

async function loadStats() {
  try {
    stats.value = await api.playbackStats()
  } catch (e) {
    // Die Statistik ist eine Beigabe; ihr Fehlen darf die Einstellungen
    // darunter nicht unbedienbar machen.
    console.warn('Statistik nicht ladbar', e)
  }
}

/**
 * Wann ein Bild zuletzt lief — die Spalte der Liste „am laengsten nicht
 * gezeigt".
 *
 * Dort stand zuerst der Anzeigezaehler, und am Geraet las sich das als „0×"
 * neben jedem Eintrag: `show_count` ist juenger als der Bestand (E-29, mit
 * `serde(default)` nachgeruestet), vorhandene Bilder tragen also einen
 * Zeitpunkt ohne Zaehler. Vor allem aber ist die Frage dieser Liste „wann
 * zuletzt", nicht „wie oft" — danach ist sie schliesslich sortiert.
 */
function zuletzt(unix: number | null): string {
  return formatRelativeTime(unix, new Date(), t)
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

async function onRestartCycle() {
  statsBusy.value = true
  try {
    await api.restartCycle()
    await loadStats()
    restartFeedback.ok(t('show.restartCycleDone'))
  } catch (e) {
    restartFeedback.error(message(e))
  } finally {
    statsBusy.value = false
  }
}

async function onResetHistory() {
  // Die Zahl steht schon in der Statistik — die Rueckfrage nennt sie, damit
  // niemand raten muss, wie viel er gerade verwirft.
  const betroffen = stats.value?.eligible ?? 0
  const go = await confirmAction(
    t('show.resetHistoryTitle', { n: betroffen }),
    t('show.resetHistoryBody'),
    t('show.resetHistory'),
  )
  if (!go) return

  statsBusy.value = true
  try {
    const n = await api.resetHistory()
    await loadStats()
    resetFeedback.ok(t('show.resetHistoryDone', { n }))
  } catch (e) {
    resetFeedback.error(message(e))
  } finally {
    statsBusy.value = false
  }
}

/**
 * Zulässige Anzeigedauern (FA-02: 5 Sekunden bis 30 Minuten).
 *
 * Feste Stufen statt eines freien Feldes — auf einem Touchgerät ist die
 * Auswahl schneller, und unsinnige Zwischenwerte entstehen gar nicht erst.
 */
const INTERVALS = [5, 10, 15, 30, 60, 120, 300, 600, 1800]

const ORDERS: PlayOrder[] = ['smart', 'random', 'fileName', 'chronological']
const FIT_MODES: FitMode[] = ['contain', 'cover']
const CLOCK_STYLES: ClockStyle[] = ['digital', 'analog']
const ORIENTATIONS: Orientation[] = ['landscape', 'portrait', 'auto']

// ── Auswahl der Bilder (F5) ──────────────────────────────────────────────────

/**
 * Jahre und Absender kommen aus dem Backend, nicht aus der Konfiguration:
 * welche es gibt, ergibt sich aus dem Bestand und aendert sich mit jedem Sync.
 */
const facets = ref<FilterFacets>({ years: [], senders: [], undated: 0 })

onMounted(async () => {
  void loadStats()
  facets.value = await api.filterFacets()
})

const QUICK: TimeFilter['type'][] = ['all', 'last12Months', 'thisYear']

function timeType(): TimeFilter['type'] {
  return cfg.value?.filter.time.type ?? 'all'
}

function selectedYears(): number[] {
  const t = cfg.value?.filter.time
  return t?.type === 'years' ? t.years : []
}

function setQuick(type: TimeFilter['type']) {
  store.patch((d) => {
    d.filter.time = { type } as TimeFilter
  })
}

/**
 * Ein Jahr zu- oder abwaehlen.
 *
 * Die leere Liste bedeutet "alle" -- wer das letzte Jahr abwaehlt, bekommt
 * also wieder alles statt einer leeren Diashow, aus der kein Weg zurueckfuehrt.
 */
function toggleYear(year: number) {
  store.patch((d) => {
    const current = d.filter.time.type === 'years' ? [...d.filter.time.years] : []
    const at = current.indexOf(year)
    if (at >= 0) current.splice(at, 1)
    else current.push(year)
    d.filter.time = { type: 'years', years: current.sort((a, b) => b - a) }
  })
}

function toggleSender(sender: string) {
  store.patch((d) => {
    const at = d.filter.senders.indexOf(sender)
    if (at >= 0) d.filter.senders.splice(at, 1)
    else d.filter.senders.push(sender)
  })
}

function orderLabel(order: PlayOrder): string {
  return t(
    {
      smart: 'show.orderSmart',
      random: 'show.orderRandom',
      fileName: 'show.orderFileName',
      chronological: 'show.orderChronological',
    }[order],
  )
}

</script>

<template>
  <div v-if="cfg" class="pane ss-scroll">
    <section>
      <SettingRow :label="t('show.interval')">
        <select
          :value="cfg.intervalSeconds"
          class="narrow"
          @change="store.patch((d) => (d.intervalSeconds = Number(($event.target as HTMLSelectElement).value)))"
        >
          <option v-for="s in INTERVALS" :key="s" :value="s">{{ formatInterval(s, t) }}</option>
        </select>
      </SettingRow>

      <SettingRow :label="t('show.order')">
        <select
          :value="cfg.order"
          class="wide"
          @change="store.patch((d) => (d.order = ($event.target as HTMLSelectElement).value as PlayOrder))"
        >
          <option v-for="o in ORDERS" :key="o" :value="o">{{ orderLabel(o) }}</option>
        </select>
      </SettingRow>

      <!-- Ganz oben, weil davon abhängt, wie alles darunter aussieht (E-26). -->
      <SettingRow :label="t('show.orientation')" :hint="t('show.orientationHint')">
        <div class="ss-segmented">
          <button
            v-for="o in ORIENTATIONS"
            :key="o"
            class="ss-segment"
            :class="{ active: cfg.orientation === o }"
            @click="store.patch((d) => (d.orientation = o))"
          >
            {{ t(`orientation.${o}`) }}
          </button>
        </div>
      </SettingRow>

      <!-- Auswahl der Bilder (F5). Steht vor der Reihenfolge: erst wird
           ausgewaehlt, dann gemischt. -->
      <SettingRow :label="t('filter.time')">
        <div class="ss-segmented">
          <button
            v-for="q in QUICK"
            :key="q"
            class="ss-segment"
            :class="{ active: timeType() === q }"
            @click="setQuick(q)"
          >
            {{ t(`filter.${q}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow
        v-if="facets.years.length > 0"
        :label="t('filter.years')"
        :hint="t('filter.yearsHint')"
        stacked
      >
        <div class="chips">
          <button
            v-for="[year, count] in facets.years"
            :key="year"
            class="chip"
            :class="{ active: selectedYears().includes(year) }"
            @click="toggleYear(year)"
          >
            {{ year }} <span class="count">{{ count }}</span>
          </button>
        </div>
      </SettingRow>

      <SettingRow v-if="facets.senders.length > 0" :label="t('filter.senders')" stacked>
        <div class="chips">
          <button
            v-for="[sender, count] in facets.senders"
            :key="sender"
            class="chip"
            :class="{ active: cfg.filter.senders.includes(sender) }"
            @click="toggleSender(sender)"
          >
            {{ sender }} <span class="count">{{ count }}</span>
          </button>
        </div>
      </SettingRow>

      <SettingRow
        v-if="facets.undated > 0"
        :label="t('filter.undated', { n: facets.undated })"
        :hint="t('filter.undatedHint')"
      >
        <ToggleSwitch
          :model-value="cfg.filter.includeUndated"
          :label="t('filter.undated', { n: facets.undated })"
          @update:model-value="(v) => store.patch((d) => (d.filter.includeUndated = v))"
        />
      </SettingRow>

      <!-- Feineinstellungen der Ziehung (E-29). Nur sichtbar, wo sie wirken:
           ein Schalter, der nichts tut, ist schlimmer als keiner. -->
      <template v-if="cfg.order === 'smart'">
        <SettingRow :label="t('show.newBoost')" :hint="t('show.newBoostHint')">
          <ToggleSwitch
            :model-value="cfg.playback.newBoost"
            :label="t('show.newBoost')"
            @update:model-value="(v) => store.patch((d) => (d.playback.newBoost = v))"
          />
        </SettingRow>

        <SettingRow :label="t('show.leastRecentlyShown')">
          <ToggleSwitch
            :model-value="cfg.playback.leastRecentlyShown"
            :label="t('show.leastRecentlyShown')"
            @update:model-value="(v) => store.patch((d) => (d.playback.leastRecentlyShown = v))"
          />
        </SettingRow>

        <SettingRow :label="t('show.clusterFilter')" :hint="t('show.clusterFilterHint')">
          <ToggleSwitch
            :model-value="cfg.playback.clusterFilter"
            :label="t('show.clusterFilter')"
            @update:model-value="(v) => store.patch((d) => (d.playback.clusterFilter = v))"
          />
        </SettingRow>
      </template>

      <SettingRow v-if="cfg.order === 'chronological'" :label="t('show.direction')">
        <div class="ss-segmented">
          <button
            v-for="newest in [false, true]"
            :key="String(newest)"
            class="ss-segment"
            :class="{ active: cfg.playback.newestFirst === newest }"
            @click="store.patch((d) => (d.playback.newestFirst = newest))"
          >
            {{ newest ? t('show.directionNewest') : t('show.directionOldest') }}
          </button>
        </div>
      </SettingRow>

      <SettingRow
        :label="t('show.fitMode')"
        :hint="cfg.fitMode === 'contain' ? t('show.fitContainHint') : t('show.fitCoverHint')"
      >
        <div class="ss-segmented">
          <button
            v-for="mode in FIT_MODES"
            :key="mode"
            class="ss-segment"
            :class="{ active: cfg.fitMode === mode }"
            @click="store.patch((d) => (d.fitMode = mode))"
          >
            {{ mode === 'contain' ? t('show.fitContain') : t('show.fitCover') }}
          </button>
        </div>
      </SettingRow>

      <SettingRow
        :label="t('show.portraitMode')"
        :hint="
          cfg.fitMode === 'contain'
            ? t('show.portraitModeContainHint')
            : t('show.portraitModeHint')
        "
      >
        <div class="ss-segmented">
          <button
            v-for="m in PORTRAIT_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: (cfg.portraitMode ?? (cfg.pairMode ? 'pair' : 'fill')) === m }"
            :disabled="cfg.fitMode === 'contain' && m !== 'pair'"
            @click="
              store.patch((d) => {
                d.portraitMode = m
                d.pairMode = m === 'pair'
              })
            "
          >
            {{ t(`portraitMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.smartCrop')" :hint="t('show.smartCropHint')">
        <ToggleSwitch
          :model-value="cfg.smartCrop ?? true"
          :label="t('show.smartCrop')"
          @update:model-value="(v) => store.patch((d) => (d.smartCrop = v))"
        />
      </SettingRow>
    </section>

    <!-- Wartung F1–F3 (E-31): Statistik und Durchlauf stehen bei der
         Wiedergabe, nicht in einem eigenen Bereich. -->
    <section v-if="stats">
      <h3 class="ss-label">{{ t('show.maintenance') }}</h3>

      <dl class="stats">
        <div>
          <dt>{{ t('show.statTotal') }}</dt>
          <dd>{{ stats.total }}</dd>
        </div>
        <div>
          <dt>{{ t('show.statEligible') }}</dt>
          <dd>{{ stats.eligible }}</dd>
        </div>
        <div>
          <dt>{{ t('show.statNeverShown') }}</dt>
          <dd>{{ stats.neverShown }}</dd>
        </div>
      </dl>

      <p class="progress-line">
        {{ t('show.statBag', { n: stats.bagRemaining, total: stats.eligible }) }}
        <span class="cycles">{{ t('show.statCycles', { n: stats.cycles }) }}</span>
      </p>

      <div v-if="stats.mostShown.length" class="tops">
        <div class="top">
          <h4 class="ss-label">{{ t('show.statMostShown') }}</h4>
          <ol>
            <li v-for="e in stats.mostShown" :key="e.id">
              <span class="name">{{ e.fileName }}</span>
              <span class="value">{{ t('show.statTimes', { n: e.showCount }) }}</span>
            </li>
          </ol>
        </div>
        <div class="top">
          <h4 class="ss-label">{{ t('show.statLongestUnseen') }}</h4>
          <ol>
            <li v-for="e in stats.longestUnseen" :key="e.id">
              <span class="name">{{ e.fileName }}</span>
              <span class="value">{{ zuletzt(e.lastShown) }}</span>
            </li>
          </ol>
        </div>
      </div>
      <p v-else class="muted">{{ t('show.statNone') }}</p>

      <SettingRow :label="t('show.restartCycle')" :hint="t('show.restartCycleHint')">
        <SsFeedback :feedback="restartFeedback.feedback.value" />
        <SsButton variant="secondary" :disabled="statsBusy" @click="onRestartCycle">
          {{ t('show.restartCycle') }}
        </SsButton>
      </SettingRow>

      <SettingRow :label="t('show.resetHistory')" :hint="t('show.resetHistoryHint')">
        <SsFeedback :feedback="resetFeedback.feedback.value" />
        <SsButton variant="danger" :disabled="statsBusy" @click="onResetHistory">
          {{ t('show.resetHistory') }}
        </SsButton>
      </SettingRow>
    </section>

    <section>
      <h3 class="ss-label">{{ t('show.title') }}</h3>

      <SettingRow :label="t('show.transition')">
        <ToggleSwitch
          :model-value="cfg.transition.enabled"
          :label="t('show.transition')"
          @update:model-value="(v) => store.patch((d) => (d.transition.enabled = v))"
        />
      </SettingRow>

      <SettingRow v-if="cfg.transition.enabled" :label="t('show.transitionDuration')">
        <div class="slider">
          <input
            type="range"
            min="200"
            max="4000"
            step="100"
            :value="cfg.transition.durationMs"
            @change="store.patch((d) => (d.transition.durationMs = Number(($event.target as HTMLInputElement).value)))"
          />
          <span class="value">{{ (cfg.transition.durationMs / 1000).toFixed(1) }} s</span>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.kenBurns')" :hint="t('show.kenBurnsHint')">
        <ToggleSwitch
          :model-value="cfg.kenBurns"
          :label="t('show.kenBurns')"
          @update:model-value="(v) => store.patch((d) => (d.kenBurns = v))"
        />
      </SettingRow>

      <SettingRow :label="t('show.includeVideos')" :hint="t('show.includeVideosHint')">
        <ToggleSwitch
          :model-value="cfg.includeVideos"
          :label="t('show.includeVideos')"
          @update:model-value="(v) => store.patch((d) => (d.includeVideos = v))"
        />
      </SettingRow>

      <SettingRow
        v-if="cfg.includeVideos"
        :label="t('show.videoAutoplay')"
        :hint="t('show.videoAutoplayHint')"
      >
        <ToggleSwitch
          :model-value="cfg.videoAutoplay ?? true"
          :label="t('show.videoAutoplay')"
          @update:model-value="(v) => store.patch((d) => (d.videoAutoplay = v))"
        />
      </SettingRow>

      <SettingRow
        v-if="cfg.includeVideos"
        :label="t('show.maxVideoBytes')"
        :hint="t('show.maxVideoBytesHint')"
      >
        <select
          :value="cfg.maxVideoBytes"
          class="narrow"
          @change="store.patch((d) => (d.maxVideoBytes = Number(($event.target as HTMLSelectElement).value)))"
        >
          <option v-for="bytes in VIDEO_SIZE_OPTIONS" :key="bytes" :value="bytes">
            {{ Math.round(bytes / (1024 * 1024)) }} MB
          </option>
        </select>
      </SettingRow>
    </section>

    <section>
      <h3 class="ss-label">{{ t('show.overlays') }}</h3>

      <SettingRow :label="t('show.showClock')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: cfg.overlays.showClock === m }"
            @click="store.patch((d) => (d.overlays.showClock = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow v-if="cfg.overlays.showClock !== 'off'" :label="t('show.clockStyle')">
        <div class="ss-segmented">
          <button
            v-for="style in CLOCK_STYLES"
            :key="style"
            class="ss-segment"
            :class="{ active: cfg.overlays.clockStyle === style }"
            @click="store.patch((d) => (d.overlays.clockStyle = style))"
          >
            {{ t(`clock.${style}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showDate')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: cfg.overlays.showDate === m }"
            @click="store.patch((d) => (d.overlays.showDate = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showFileName')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: cfg.overlays.showFileName === m }"
            @click="store.patch((d) => (d.overlays.showFileName = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showTakenAt')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: cfg.overlays.showTakenAt === m }"
            @click="store.patch((d) => (d.overlays.showTakenAt = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showFolderName')" :hint="t('show.showFolderNameHint')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: cfg.overlays.showFolderName === m }"
            @click="store.patch((d) => (d.overlays.showFolderName = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showLocation')" :hint="t('show.showLocationHint')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: (cfg.overlays.showLocation ?? 'off') === m }"
            @click="store.patch((d) => (d.overlays.showLocation = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showSettingsButton')" :hint="t('show.showSettingsButtonHint')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: cfg.overlays.showSettingsButton === m }"
            @click="store.patch((d) => (d.overlays.showSettingsButton = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showExcludeButton')" :hint="t('show.showExcludeButtonHint')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: cfg.overlays.showExcludeButton === m }"
            @click="store.patch((d) => (d.overlays.showExcludeButton = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.showRotateButton')" :hint="t('show.showRotateButtonHint')">
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: (cfg.overlays.showRotateButton ?? 'onTap') === m }"
            @click="store.patch((d) => (d.overlays.showRotateButton = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow
        v-if="cfg.includeVideos"
        :label="t('show.showVideoControls')"
        :hint="t('show.showVideoControlsHint')"
      >
        <div class="ss-segmented">
          <button
            v-for="m in OVERLAY_MODES"
            :key="m"
            class="ss-segment"
            :class="{ active: (cfg.overlays.showVideoControls ?? 'onTap') === m }"
            @click="store.patch((d) => (d.overlays.showVideoControls = m))"
          >
            {{ t(`overlayMode.${m}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow
        :label="t('show.quarantineHint')"
        :hint="t('show.quarantineHintHint')"
      >
        <ToggleSwitch
          :model-value="cfg.overlays.showQuarantineHint"
          :label="t('show.quarantineHint')"
          @update:model-value="(v) => store.patch((d) => (d.overlays.showQuarantineHint = v))"
        />
      </SettingRow>

      <SettingRow :label="t('show.momentWindow')" :hint="t('show.momentWindowHint')">
        <div class="ss-segmented">
          <button
            v-for="w in MOMENT_WINDOWS"
            :key="w"
            class="ss-segment"
            :class="{ active: (cfg.overlays.momentWindow ?? 'hour1') === w }"
            @click="store.patch((d) => (d.overlays.momentWindow = w))"
          >
            {{ t(`momentWindow.${w}`) }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.momentLimit')" :hint="t('show.momentLimitHint')">
        <div class="ss-segmented">
          <button
            v-for="n in MOMENT_LIMITS"
            :key="n"
            class="ss-segment"
            :class="{ active: (cfg.overlays.momentLimit ?? 10) === n }"
            @click="store.patch((d) => (d.overlays.momentLimit = n))"
          >
            {{ n }}
          </button>
        </div>
      </SettingRow>

      <SettingRow :label="t('show.pixelShift')" :hint="t('show.pixelShiftHint')">
        <ToggleSwitch
          :model-value="cfg.overlays.pixelShift"
          :label="t('show.pixelShift')"
          @update:model-value="(v) => store.patch((d) => (d.overlays.pixelShift = v))"
        />
      </SettingRow>

      <div class="layout-block">
        <div class="layout-head">
          <div class="layout-title">{{ t('show.overlayLayout') }}</div>
          <div class="layout-hint">{{ t('show.overlayLayoutHint') }}</div>
        </div>
        <OverlayLayoutEditor
          :clock-zone="cfg.overlays.clockZone ?? 'bottomLeft'"
          :caption-zone="cfg.overlays.captionZone ?? 'bottomRight'"
          :clock-scale="cfg.overlays.clockScale ?? 'medium'"
          :caption-scale="cfg.overlays.captionScale ?? 'medium'"
          @update-zones="
            (cz, capz) =>
              store.patch((d) => {
                d.overlays.clockZone = cz
                d.overlays.captionZone = capz
              })
          "
          @update:clock-scale="(s) => store.patch((d) => (d.overlays.clockScale = s))"
          @update:caption-scale="(s) => store.patch((d) => (d.overlays.captionScale = s))"
        />
      </div>
    </section>

    <!-- Die Ausschlussliste (FA-30) sitzt seit E-25 im Bild-Browser: dort
         steht sie mit Vorschaubildern statt als Verzeichnis von Dateinamen. -->
  </div>
</template>

<style scoped>
/* ── Statistik (Wartung F1) ──────────────────────────────────────────────── */

.stats {
  display: flex;
  flex-wrap: wrap;
  gap: var(--ss-space-1) var(--ss-space-4);
  margin: var(--ss-space-2) 0 12px;
}

.stats div {
  display: flex;
  align-items: baseline;
  gap: 8px;
}

.stats dt {
  order: 2;
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
}

/* Die Zahl zuerst und groesser: sie ist die Antwort, die Beschriftung nur
   die Frage dazu. Kennzahlen stehen in der Display-Schrift (E-60). */
.stats dd {
  order: 1;
  margin: 0;
  font-family: var(--ss-font-display);
  font-size: var(--ss-fs-xl);
  font-variant-numeric: tabular-nums;
  color: var(--ss-accent);
}

.progress-line {
  margin: 0 0 var(--ss-space-2);
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
}

.progress-line .cycles {
  margin-left: 14px;
}

.tops {
  display: flex;
  flex-wrap: wrap;
  gap: var(--ss-space-3);
  margin-bottom: var(--ss-space-2);
}

.top {
  flex: 1 1 260px;
  min-width: 0;
}

.top ol {
  margin: 6px 0 0;
  padding-left: 20px;
  font-size: var(--ss-fs-m);
}

.top li {
  display: flex;
  gap: 10px;
  padding: 2px 0;
}

/* Der Dateiname darf kuerzen, die Zahl daneben nie — sonst steht dort „12…" */
.top .name {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.top .value {
  flex: 0 0 auto;
  font-variant-numeric: tabular-nums;
  color: var(--ss-text-dim);
}

.pane {
  height: 100%;
  padding-right: 8px;
}

section {
  margin-bottom: var(--ss-space-4);
}

section > .ss-label {
  display: block;
}

.narrow {
  width: 160px;
}

.wide {
  width: 240px;
}

/* Jahre und Absender als Chips: eine Mehrfachauswahl mit zwanzig Jahren
   waere als Liste von Schaltern unbedienbar. */
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--ss-space-1);
}

.chip {
  padding: 0 var(--ss-space-2);
  border: 1px solid var(--ss-border-strong);
  border-radius: var(--ss-radius-pill);
  font-size: var(--ss-fs-m);
  color: var(--ss-text-muted);
  transition: background var(--ss-transition), color var(--ss-transition);
}

.chip.active {
  background: var(--ss-surface-accent);
  color: var(--ss-selected-text);
}

.chip .count {
  margin-left: 6px;
  font-size: var(--ss-fs-s);
  color: var(--ss-text-faint);
  font-variant-numeric: tabular-nums;
}

.slider {
  display: flex;
  align-items: center;
  gap: 14px;
}

.slider input {
  width: 240px;
}

.value {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
  min-width: 48px;
  font-variant-numeric: tabular-nums;
}

.muted {
  padding: 10px 0;
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
}

.layout-block {
  padding: 16px 0 8px;
  border-top: 1px solid var(--ss-border-soft);
}

.layout-head {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-bottom: 4px;
}

.layout-title {
  font-size: var(--ss-fs-l);
  color: var(--ss-text-strong);
}

.layout-hint {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
}

</style>
