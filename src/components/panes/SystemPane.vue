<script setup lang="ts">
/**
 * Cache, Sprache, Smart-Home-Ansicht, Heimnetz-Steuerung und
 * Konfigurationsdateien (FA-27, FA-31, FA-43, FA-45, FA-46, FA-55, NF-09, NF-12).
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { useI18n } from 'vue-i18n'
import SettingRow from '../SettingRow.vue'
import SsButton from '../SsButton.vue'
import SsFeedback from '../SsFeedback.vue'
import ToggleSwitch from '../ToggleSwitch.vue'
import LicensesModal from '../LicensesModal.vue'
import WhatsNewModal from '../WhatsNewModal.vue'
import { confirmAction } from '@/composables/useConfirm'
import { useFeedback } from '@/composables/useFeedback'
import * as api from '@/lib/api'
import {
  CACHE_STEP_GB,
  MIN_CACHE_GB,
  activeVolume,
  bytesToSliderGb,
  computeMaxCacheGb,
  formatCacheGb,
  sliderGbToBytes,
} from '@/lib/cacheStorage'
import { getCurrentReleaseNotes } from '@/lib/whatsNew'
import { useConfigStore } from '@/stores/config'
import { formatBytes } from '@/lib/format'
import { currentDevice } from '@/lib/device'
import { backupFileName, isAvailable, openTextFile, saveTextFile } from '@/lib/saf'
import { localeTag, type Language } from '@/lib/i18n'
import { CORNERS, timeoutChoices, timeoutLabel, urlWasRejected } from '@/lib/smartHome'
import {
  EVENTS,
  type ButtonCorner,
  type CacheMoveProgress,
  type CacheStorageStatus,
  type DatabaseCheck,
  type MqttStatus,
  type StorageBreakdown,
  type StorageVolume,
} from '@/lib/types'

const { t } = useI18n()
const store = useConfigStore()

/**
 * Rückmeldungen, jede neben ihrem Auslöser (E-62).
 *
 * Vorher lief alles über eine einzige Zeile ganz unten bei „Konfiguration" —
 * auch „Passwort gespeichert" zum MQTT-Feld weit darüber, das dort niemand
 * mehr sah, der gerade auf „Speichern" getippt hatte.
 */
const passwordFeedback = useFeedback()
const reconnectFeedback = useFeedback()
const configFeedback = useFeedback()
const dbFeedback = useFeedback()
const reportFeedback = useFeedback()
const copyFeedback = useFeedback()
const smartHomeFeedback = useFeedback()
const storageFeedback = useFeedback()

const storageStatus = ref<CacheStorageStatus | null>(null)
const storageBusy = ref(false)
const moveProgress = ref<CacheMoveProgress | null>(null)
let unlistenCacheMove: UnlistenFn | null = null

const mqttPassword = ref('')
const mqttHasPassword = ref(false)
const mqttReconnecting = ref(false)

/**
 * Verbindungszustand, live.
 *
 * Kommt per Ereignis aus dem Backend, nicht per Abfrage: bei falscher
 * Broker-Adresse wiederholt der Client im Fünf-Sekunden-Takt, und der Nutzer
 * soll sehen, dass es hakt — samt Grund.
 */
const mqtt = ref<MqttStatus>({ running: false, connected: false, lastError: null })
let unlistenMqtt: UnlistenFn | null = null

/**
 * Fassung der laufenden App.
 *
 * Aus dem Backend statt als feste Zeichenkette: hier stand `0.1.0`, waehrend
 * Paket, Cargo-Manifest und `tauri.conf.json` laengst auf 1.0.0 standen. Wer
 * eine Fehlermeldung schickt, nennt darin die Fassung aus dieser Zeile — eine
 * falsche schickt die Fehlersuche in die Irre.
 *
 * Leer, bis die Antwort da ist: eine Platzhalterzahl waere wieder eine
 * Versionsnummer, die von nichts abhaengt.
 */
const version = ref('')
const showWhatsNew = ref(false)
const showLicenses = ref(false)
const manualWhatsNewReleases = computed(() => getCurrentReleaseNotes(version.value))

onMounted(async () => {
  void loadBreakdown()
  void loadStorageStatus()
  version.value = await api.appVersion().catch(() => '')
  mqttHasPassword.value = await api.hasMqttPassword().catch(() => false)
  mqtt.value = await api.mqttStatus().catch(() => mqtt.value)
  unlistenMqtt = await listen<MqttStatus>(EVENTS.mqtt, (e) => {
    mqtt.value = e.payload
  })
  unlistenCacheMove = await listen<CacheMoveProgress>(EVENTS.cacheMove, (e) => {
    moveProgress.value = e.payload
  })
})

onBeforeUnmount(() => {
  unlistenMqtt?.()
  unlistenCacheMove?.()
})

async function reconnectMqtt() {
  mqttReconnecting.value = true
  try {
    mqtt.value = await api.mqttReconnect()
    reconnectFeedback.clear()
  } catch (e) {
    reconnectFeedback.error(message(e))
  } finally {
    mqttReconnecting.value = false
  }
}

/** Passwort getrennt von der übrigen Konfiguration speichern (NF-05). */
async function saveMqttPassword() {
  try {
    await api.setMqttPassword(mqttPassword.value)
    mqttHasPassword.value = mqttPassword.value.length > 0
    mqttPassword.value = ''
    passwordFeedback.ok(t('system.mqttPasswordSaved'))
  } catch (e) {
    passwordFeedback.error(message(e))
  }
}

const cfg = computed(() => store.config)
const locale = computed(() => localeTag(cfg.value?.language ?? 'auto'))

const LANGUAGES: Language[] = ['auto', 'de', 'en']

// ── Cache-Größe & Speicherort (E-99) ─────────────────────────────────────────

const currentVolume = computed(() => activeVolume(storageStatus.value))
const maxCacheGb = computed(() =>
  computeMaxCacheGb(
    currentVolume.value,
    storageStatus.value?.cacheBytes ?? store.stats?.bytes ?? 0,
  ),
)
const sliderGb = ref(2)

watch(
  [() => cfg.value?.cache.maxBytes, maxCacheGb],
  ([bytes, maxGb]) => {
    if (typeof bytes === 'number') {
      sliderGb.value = bytesToSliderGb(bytes, maxGb)
    }
  },
  { immediate: true },
)

const showStorageLocation = computed(
  () => (storageStatus.value?.volumes.length ?? 0) > 1 || Boolean(storageStatus.value?.missingSd),
)

const movePercent = computed(() => {
  const p = moveProgress.value
  if (!p || p.totalBytes <= 0) return 0
  return Math.min(100, Math.round((p.copiedBytes / p.totalBytes) * 100))
})

function volumeLabel(vol: StorageVolume): string {
  return vol.id === 'device' ? t('system.storageDevice') : vol.label
}

async function loadStorageStatus() {
  storageStatus.value = await api.cacheStorageStatus().catch(() => null)
}

function onCacheSizeInput(event: Event) {
  sliderGb.value = Number((event.target as HTMLInputElement).value)
}

async function onCacheSizeCommit(event: Event) {
  const gb = Number((event.target as HTMLInputElement).value)
  sliderGb.value = gb
  await store.patch((d) => (d.cache.maxBytes = sliderGbToBytes(gb)))
  await store.refreshStats()
}

const cacheFull = computed(() => {
  const s = store.stats
  if (!s || s.maxBytes === 0) return false
  return s.bytes >= s.maxBytes && (s.reclaimableBytes ?? 0) === 0
})

async function selectVolume(vol: StorageVolume) {
  if (!storageStatus.value || storageBusy.value || !vol.ready) return
  if (vol.id === storageStatus.value.currentVolumeId && !storageStatus.value.missingSd) return

  const target = volumeLabel(vol)
  const go = await confirmAction(
    t('system.storageMoveTitle'),
    t('system.storageMoveBody', { target }),
    t('system.storageMoveConfirm'),
  )
  if (!go) return

  storageBusy.value = true
  moveProgress.value = { copiedBytes: 0, totalBytes: 0, copiedFiles: 0, totalFiles: 0 }
  storageFeedback.clear()
  try {
    storageStatus.value = await api.moveCacheStorage(vol.id)
    await store.refreshStats()
    await loadBreakdown()
    storageFeedback.ok(t('system.storageMoved', { target }))
  } catch (e) {
    storageFeedback.error(message(e))
    await loadStorageStatus()
  } finally {
    storageBusy.value = false
    moveProgress.value = null
  }
}

async function cancelMove() {
  await api.cancelCacheMove().catch(() => {})
}

async function switchToDevice() {
  if (storageBusy.value) return
  storageBusy.value = true
  storageFeedback.clear()
  try {
    storageStatus.value = await api.switchMissingSdToDevice()
    await store.refreshStats()
    await loadBreakdown()
    storageFeedback.ok(t('system.storageSwitchedToDevice'))
  } catch (e) {
    storageFeedback.error(message(e))
  } finally {
    storageBusy.value = false
  }
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

// ── Smart-Home-Ansicht (FA-46) ──────────────────────────────────────────────

/**
 * Adresse übernehmen. Das Backend leert alles, was nicht mit http oder https
 * beginnt (`smart_home::sanitize_url`); das sagt die Rückmeldung neben dem
 * Feld, sonst sähe es aus, als hätte das Feld die Eingabe vergessen.
 */
async function setSmartHomeUrl(value: string) {
  smartHomeFeedback.clear()
  try {
    await store.patch((d) => (d.smartHome.url = value))
    if (urlWasRejected(value, store.config?.smartHome?.url ?? '')) {
      smartHomeFeedback.error(t('system.smartHomeUrlRejected'))
    }
  } catch (e) {
    smartHomeFeedback.error(message(e))
  }
}

function timeoutText(seconds: number): string {
  const { key, n } = timeoutLabel(seconds)
  return key === 'system.smartHomeMinutes'
    ? t('system.smartHomeMinutes', { n }, n)
    : t('system.smartHomeSeconds', { n })
}

/** Ausgeschrieben statt zusammengesetzt, damit der Schlüsseltest sie sieht. */
function cornerText(corner: ButtonCorner): string {
  switch (corner) {
    case 'topLeft':
      return t('system.smartHomeCornerTopLeft')
    case 'bottomLeft':
      return t('system.smartHomeCornerBottomLeft')
    case 'bottomRight':
      return t('system.smartHomeCornerBottomRight')
    default:
      return t('system.smartHomeCornerTopRight')
  }
}

// ── Speicher, Datenbank, Diagnose (Wartung F9–F11, E-31) ────────────────────
// Nach E-31 kein eigener Navigationsbereich: was den Speicher und die Ablage
// betrifft, steht bei System.
const breakdown = ref<StorageBreakdown | null>(null)
const dbCheck = ref<DatabaseCheck | null>(null)
const dbBusy = ref(false)
const report = ref<string | null>(null)

async function loadBreakdown() {
  try {
    breakdown.value = await api.storageBreakdown()
  } catch (e) {
    // Beigabe: ihr Fehlen darf die Einstellungen darunter nicht sperren.
    console.warn('Speicheruebersicht nicht ladbar', e)
  }
}

async function runCheck() {
  dbBusy.value = true
  dbFeedback.clear()
  try {
    dbCheck.value = await api.checkDatabase()
  } catch (e) {
    dbFeedback.error(message(e))
  } finally {
    dbBusy.value = false
  }
}

async function runRepair() {
  const c = dbCheck.value
  if (!c) return
  const go = await confirmAction(
    t('system.databaseRepairTitle'),
    t('system.databaseRepairBody', {
      orphan: c.orphanFiles.length + c.orphanThumbs.length,
      missing: c.missingFiles.length,
    }),
    t('system.databaseRepair'),
  )
  if (!go) return

  dbBusy.value = true
  try {
    const frei = await api.repairDatabase()
    dbFeedback.ok(t('system.databaseRepaired', { bytes: formatBytes(frei, locale.value) }))
    // Neu pruefen statt das alte Ergebnis stehen zu lassen: sonst boete die
    // Oberflaeche weiter „Aufraeumen" fuer etwas an, das schon weg ist.
    dbCheck.value = await api.checkDatabase()
    await loadBreakdown()
  } catch (e) {
    dbFeedback.error(message(e))
  } finally {
    dbBusy.value = false
  }
}

/** Erzeugt den Bericht und zeigt ihn, bevor er irgendwo hingeht (F11). */
async function makeReport() {
  copyFeedback.clear()
  reportFeedback.clear()
  // Geraet und Fassung aus der WebView-Kennung statt aus einem Plugin: fuer
  // zwei Zeichenketten eine Abhaengigkeit samt Android-Anteil aufzunehmen
  // stuende in keinem Verhaeltnis (siehe `lib/device.ts`).
  const { androidRelease, deviceModel } = currentDevice()
  try {
    report.value = await api.diagnosticReport(androidRelease, deviceModel)
  } catch (e) {
    // Ohne diesen Zweig blieb ein Fehlschlag unsichtbar: die Zusage wurde
    // abgelehnt, niemand fing sie auf, und die Schaltflaeche tat scheinbar
    // nichts. Am Geraet zweimal getippt, ohne eine einzige Spur.
    reportFeedback.error(message(e))
  }
}

async function copyReport() {
  if (!report.value) return
  try {
    await navigator.clipboard.writeText(report.value)
    copyFeedback.ok(t('system.diagnosticsCopied'))
  } catch (e) {
    copyFeedback.error(message(e))
  }
}

/**
 * Sicherung in eine Datei schreiben (FA-45).
 *
 * Frueher lief das ueber die Zwischenablage. Das war nur halb benutzbar: der
 * Export gelang, der Import scheiterte immer an "Read permission denied" —
 * Androids WebView kann `clipboard-read` nicht gewaehren. Eine Sicherung, die
 * man nie zurueckspielen kann, sieht funktionierend aus und ist keine.
 *
 * Ausserdem ueberlebt eine Datei, was die Zwischenablage nicht ueberlebt:
 * Neustart, Werksreset, Geraetewechsel. Genau dafuer macht man eine Sicherung.
 *
 * Auf dem Schreibtisch (Nebenprodukt, Lastenheft 1.3) gibt es keinen
 * SAF-Dialog; dort bleibt die Zwischenablage, weil sie da vollstaendig
 * funktioniert.
 */
async function exportConfig() {
  try {
    const json = await api.exportConfig()

    if (await isAvailable()) {
      const name = await saveTextFile(backupFileName(), json)
      if (name) configFeedback.ok(t('system.exportedFile', { name }))
      return
    }

    await navigator.clipboard.writeText(json)
    configFeedback.ok(t('system.exported'))
  } catch (e) {
    configFeedback.error(t('system.exportFailed', { error: message(e) }))
  }
}

/** Sicherung aus einer Datei einlesen (FA-45). Gegenstueck zu `exportConfig`. */
async function importConfig() {
  try {
    let json: string | null = null

    if (await isAvailable()) {
      const picked = await openTextFile()
      if (!picked) return
      json = picked.content
    } else {
      json = await navigator.clipboard.readText()
    }

    await api.importConfig(json)
    await store.refreshStats()
    configFeedback.ok(t('system.imported'))
  } catch (e) {
    configFeedback.error(t('system.importFailed', { error: message(e) }))
  }
}

</script>

<template>
  <div v-if="cfg" class="pane ss-scroll">
    <section>
      <h3 class="ss-label">{{ t('system.cache') }}</h3>

      <div v-if="store.stats" class="usage">
        <span>
          {{ t('system.cacheUsage', {
            used: formatBytes(store.stats.bytes, locale),
            total: formatBytes(store.stats.maxBytes, locale),
          }) }}
        </span>
        <span class="dim">{{ t('system.cacheImages', { n: store.stats.images }) }}</span>
      </div>

      <SettingRow :label="t('system.cacheSize')" :hint="t('system.cacheHint')">
        <div class="cache-size-control">
          <div class="slider">
            <input
              type="range"
              :min="MIN_CACHE_GB"
              :max="maxCacheGb"
              :step="CACHE_STEP_GB"
              :value="sliderGb"
              :disabled="storageBusy"
              aria-label="cache-size"
              @input="onCacheSizeInput"
              @change="onCacheSizeCommit"
            />
            <span class="value">{{ formatCacheGb(sliderGb, locale) }}</span>
          </div>
          <span v-if="currentVolume && currentVolume.totalBytes > 0" class="dim volume-space">
            {{
              t('system.cacheVolumeSpace', {
                free: formatBytes(currentVolume.freeBytes, locale),
                total: formatBytes(currentVolume.totalBytes, locale),
              })
            }}
          </span>
          <div v-if="cacheFull" class="missing-sd-banner" role="alert">
            <div class="missing-sd-text">
              <p>{{ t('system.cacheFullWarning') }}</p>
            </div>
          </div>
        </div>
      </SettingRow>

      <div v-if="showStorageLocation && storageStatus" class="storage-location">
        <SettingRow
          :label="t('system.storageLocation')"
          :hint="t('system.storageLocationHint')"
          stacked
        >
          <div v-if="storageStatus.missingSd" class="missing-sd-banner" role="alert">
            <div class="missing-sd-text">
              <strong>{{ t('system.storageMissingSdTitle') }}</strong>
              <p>{{ t('system.storageMissingSdBody') }}</p>
            </div>
            <SsButton variant="secondary" :busy="storageBusy" @click="switchToDevice">
              {{ t('system.storageSwitchToDevice') }}
            </SsButton>
          </div>

          <div class="volume-cards">
            <button
              v-for="vol in storageStatus.volumes"
              :key="vol.id"
              type="button"
              class="volume-card"
              :class="{
                active: vol.id === storageStatus.currentVolumeId && !storageStatus.missingSd,
              }"
              :disabled="
                storageBusy ||
                !vol.ready ||
                (vol.id === storageStatus.currentVolumeId && !storageStatus.missingSd)
              "
              @click="selectVolume(vol)"
            >
              <span class="volume-name">{{ volumeLabel(vol) }}</span>
              <span class="volume-meta">
                <template v-if="!vol.ready">{{ t('system.storageUnavailable') }}</template>
                <template v-else-if="vol.totalBytes > 0">
                  {{
                    t('system.cacheVolumeSpace', {
                      free: formatBytes(vol.freeBytes, locale),
                      total: formatBytes(vol.totalBytes, locale),
                    })
                  }}
                </template>
              </span>
            </button>
          </div>

          <div v-if="storageBusy && moveProgress" class="move-progress">
            <div class="move-progress-head">
              <span class="dim">
                {{
                  t('system.storageMoving', {
                    copied: formatBytes(moveProgress.copiedBytes, locale),
                    total: formatBytes(moveProgress.totalBytes, locale),
                    files: moveProgress.copiedFiles,
                    totalFiles: moveProgress.totalFiles,
                  })
                }}
              </span>
              <SsButton variant="secondary" @click="cancelMove">
                {{ t('common.cancel') }}
              </SsButton>
            </div>
            <progress class="move-bar" :value="movePercent" max="100" />
          </div>

          <SsFeedback :feedback="storageFeedback.feedback.value" />
        </SettingRow>
      </div>

      <SettingRow :label="t('system.prefetch')" :hint="t('system.prefetchHint')">
        <div class="slider">
          <input
            type="range"
            min="1"
            max="12"
            step="1"
            :value="cfg.cache.prefetchCount"
            @change="store.patch((d) => (d.cache.prefetchCount = Number(($event.target as HTMLInputElement).value)))"
          />
          <span class="value">{{ cfg.cache.prefetchCount }}</span>
        </div>
      </SettingRow>

      <SettingRow :label="t('system.quality')" :hint="t('system.qualityHint')">
        <div class="slider">
          <input
            type="range"
            min="40"
            max="100"
            step="5"
            :value="cfg.cache.jpegQuality"
            @change="store.patch((d) => (d.cache.jpegQuality = Number(($event.target as HTMLInputElement).value)))"
          />
          <span class="value">{{ cfg.cache.jpegQuality }}</span>
        </div>
      </SettingRow>
    </section>

    <section>
      <h3 class="ss-label">{{ t('system.title') }}</h3>

      <SettingRow :label="t('system.language')">
        <select
          :value="cfg.language"
          class="narrow"
          @change="store.patch((d) => (d.language = ($event.target as HTMLSelectElement).value as Language))"
        >
          <option v-for="lang in LANGUAGES" :key="lang" :value="lang">
            {{ lang === 'auto' ? t('system.languageAuto') : lang === 'de' ? 'Deutsch' : 'English' }}
          </option>
        </select>
      </SettingRow>
    </section>

    <!-- Heimnetz-Steuerung (FA-55). Der Server wird beim Speichern sofort neu
         gebunden, ein Neustart der App ist nicht nötig. -->
    <!-- Wartung F9–F11 (E-31): Speicher und Datenbank stehen bei System. -->
    <section>
      <h3 class="ss-label">{{ t('system.storage') }}</h3>

      <div v-if="breakdown" class="breakdown">
        <div class="col">
          <h4 class="ss-label">{{ t('system.storageByYear') }}</h4>
          <ul>
            <li v-for="g in breakdown.byYear" :key="g.label">
              <span class="label">{{ g.label === '—' ? t('system.storageUnknown') : g.label }}</span>
              <span class="count">{{ t('system.storagePhotos', { n: g.count }, g.count) }}</span>
              <span class="bytes">{{ formatBytes(g.bytes, locale) }}</span>
            </li>
          </ul>
        </div>
        <div v-if="breakdown.bySender.length" class="col">
          <h4 class="ss-label">{{ t('system.storageBySender') }}</h4>
          <ul>
            <li v-for="g in breakdown.bySender" :key="g.label">
              <span class="label">{{ g.label }}</span>
              <span class="count">{{ t('system.storagePhotos', { n: g.count }, g.count) }}</span>
              <span class="bytes">{{ formatBytes(g.bytes, locale) }}</span>
            </li>
          </ul>
        </div>
      </div>

      <SettingRow :label="t('system.database')" :hint="t('system.databaseHint')">
        <SsButton variant="secondary" :busy="dbBusy" @click="runCheck">
          {{ t('system.databaseCheck') }}
        </SsButton>
      </SettingRow>

      <p v-if="dbCheck" class="db-result">
        <template v-if="dbCheck.missingFiles.length === 0 && dbCheck.orphanFiles.length === 0 && dbCheck.orphanThumbs.length === 0">
          {{ t('system.databaseClean') }}
        </template>
        <template v-else>
          {{
            t('system.databaseFound', {
              missing: dbCheck.missingFiles.length,
              orphan: dbCheck.orphanFiles.length + dbCheck.orphanThumbs.length,
              bytes: formatBytes(dbCheck.reclaimableBytes, locale),
            })
          }}
          <SsButton variant="danger" :disabled="dbBusy" @click="runRepair">
            {{ t('system.databaseRepair') }}
          </SsButton>
        </template>
        <SsFeedback :feedback="dbFeedback.feedback.value" />
      </p>
      <p v-else-if="dbFeedback.feedback.value" class="db-result">
        <SsFeedback :feedback="dbFeedback.feedback.value" />
      </p>

      <SettingRow :label="t('system.diagnostics')" :hint="t('system.diagnosticsHint')">
        <SsFeedback :feedback="reportFeedback.feedback.value" />
        <SsButton variant="secondary" @click="makeReport">
          {{ t('system.diagnosticsShow') }}
        </SsButton>
      </SettingRow>
    </section>

    <!-- Der Bericht wird gezeigt, bevor er irgendwohin geht: was das Geraet
         verlaesst, soll vorher jemand gesehen haben (F11). -->
    <div v-if="report" class="backdrop" @click.self="report = null">
      <div class="report" role="dialog" aria-modal="true">
        <pre>{{ report }}</pre>
        <div class="actions">
          <SsButton variant="primary" @click="copyReport">{{ t('system.diagnosticsCopy') }}</SsButton>
          <SsFeedback :feedback="copyFeedback.feedback.value" />
          <span class="spacer" />
          <SsButton variant="secondary" @click="report = null">{{ t('system.diagnosticsClose') }}</SsButton>
        </div>
      </div>
    </div>

    <!-- FA-46: die Smart-Home-Ansicht hinter dem Tipp in die Mitte (E-73).
         Rückkehrzeit und Ecke erst mit Adresse, die Ecke nur mit Knopf —
         was ohne Wirkung ist, steht nicht da (wie bei E-22). -->
    <section v-if="cfg.smartHome" class="smart-home">
      <h3 class="ss-label">{{ t('system.smartHome') }}</h3>

      <SettingRow :label="t('system.smartHomeUrl')" :hint="t('system.smartHomeUrlHint')" stacked>
        <input
          type="url"
          inputmode="url"
          autocapitalize="off"
          autocomplete="off"
          spellcheck="false"
          :placeholder="t('system.smartHomeUrlPlaceholder')"
          :value="cfg.smartHome.url"
          @change="setSmartHomeUrl(($event.target as HTMLInputElement).value)"
        />
        <SsFeedback :feedback="smartHomeFeedback.feedback.value" />
      </SettingRow>

      <template v-if="cfg.smartHome.url">
        <SettingRow :label="t('system.smartHomeTimeout')" :hint="t('system.smartHomeTimeoutHint')">
          <select
            :value="cfg.smartHome.timeoutSeconds"
            class="narrow"
            @change="store.patch((d) => (d.smartHome.timeoutSeconds = Number(($event.target as HTMLSelectElement).value)))"
          >
            <option v-for="s in timeoutChoices(cfg.smartHome.timeoutSeconds)" :key="s" :value="s">
              {{ timeoutText(s) }}
            </option>
          </select>
        </SettingRow>

        <SettingRow :label="t('system.smartHomeButton')" :hint="t('system.smartHomeButtonHint')">
          <ToggleSwitch
            :model-value="cfg.smartHome.showBackButton"
            :label="t('system.smartHomeButton')"
            @update:model-value="(v) => store.patch((d) => (d.smartHome.showBackButton = v))"
          />
        </SettingRow>

        <SettingRow v-if="cfg.smartHome.showBackButton" :label="t('system.smartHomeCorner')">
          <select
            :value="cfg.smartHome.backButtonCorner"
            class="narrow"
            @change="store.patch((d) => (d.smartHome.backButtonCorner = ($event.target as HTMLSelectElement).value as ButtonCorner))"
          >
            <option v-for="c in CORNERS" :key="c" :value="c">{{ cornerText(c) }}</option>
          </select>
        </SettingRow>
      </template>
    </section>

    <section>
      <h3 class="ss-label">{{ t('system.remote') }}</h3>

      <SettingRow :label="t('system.remote')" :hint="t('system.remoteHint')">
        <ToggleSwitch
          :model-value="cfg.remote.enabled"
          :label="t('system.remote')"
          @update:model-value="(v) => store.patch((d) => (d.remote.enabled = v))"
        />
      </SettingRow>

      <template v-if="cfg.remote.enabled">
        <SettingRow :label="t('system.remotePort')" :hint="t('system.remoteAddress', { port: cfg.remote.port })">
          <input
            type="number"
            class="narrow"
            min="1024"
            max="65535"
            :value="cfg.remote.port"
            @change="store.patch((d) => (d.remote.port = Number(($event.target as HTMLInputElement).value)))"
          />
        </SettingRow>

        <SettingRow :label="t('system.remoteToken')" :hint="t('system.remoteTokenHint')" stacked>
          <input
            type="text"
            autocapitalize="off"
            autocomplete="off"
            spellcheck="false"
            :value="cfg.remote.token"
            @change="store.patch((d) => (d.remote.token = ($event.target as HTMLInputElement).value))"
          />
        </SettingRow>
      </template>
    </section>

    <!-- MQTT (FA-55). Gegenstück zur REST-Steuerung: der Rahmen verbindet
         sich zum Broker, statt dass Home Assistant ihn suchen muss. -->
    <!-- E-47: der Rahmen meldet sich im Netz als Medienrenderer. Home
         Assistant findet ihn damit von selbst — der Weg ohne Broker, Adresse
         oder Passwort. Reine Anzeige der Konfiguration, keine Logik. -->
    <section>
      <h3 class="ss-label">{{ t('system.upnp') }}</h3>

      <SettingRow :label="t('system.upnp')" :hint="t('system.upnpHint')">
        <ToggleSwitch
          :model-value="cfg.upnp.enabled"
          :label="t('system.upnp')"
          @update:model-value="(v) => store.patch((d) => (d.upnp.enabled = v))"
        />
      </SettingRow>

      <SettingRow v-if="cfg.upnp.enabled" :label="t('system.upnpName')" :hint="t('system.upnpNameHint')" stacked>
        <input
          type="text"
          autocomplete="off"
          spellcheck="false"
          :value="cfg.upnp.friendlyName"
          @change="store.patch((d) => (d.upnp.friendlyName = ($event.target as HTMLInputElement).value))"
        />
      </SettingRow>
    </section>

    <section>
      <h3 class="ss-label">{{ t('system.mqtt') }}</h3>

      <SettingRow :label="t('system.mqtt')" :hint="t('system.mqttHint')">
        <ToggleSwitch
          :model-value="cfg.mqtt.enabled"
          :label="t('system.mqtt')"
          @update:model-value="(v) => store.patch((d) => (d.mqtt.enabled = v))"
        />
      </SettingRow>

      <template v-if="cfg.mqtt.enabled">
        <SettingRow :label="t('system.mqttHost')" stacked>
          <input
            type="text"
            autocapitalize="off"
            autocomplete="off"
            spellcheck="false"
            :placeholder="t('system.mqttHostPlaceholder')"
            :value="cfg.mqtt.host"
            @change="store.patch((d) => (d.mqtt.host = ($event.target as HTMLInputElement).value))"
          />
        </SettingRow>

        <SettingRow :label="t('system.mqttPort')">
          <input
            type="number"
            class="narrow"
            min="1"
            max="65535"
            :value="cfg.mqtt.port"
            @change="store.patch((d) => (d.mqtt.port = Number(($event.target as HTMLInputElement).value)))"
          />
        </SettingRow>

        <SettingRow :label="t('system.mqttUser')" stacked>
          <input
            type="text"
            autocapitalize="off"
            autocomplete="off"
            spellcheck="false"
            :value="cfg.mqtt.username"
            @change="store.patch((d) => (d.mqtt.username = ($event.target as HTMLInputElement).value))"
          />
        </SettingRow>

        <SettingRow
          :label="t('system.mqttPassword')"
          :hint="mqttHasPassword ? t('system.mqttPasswordKeep') : undefined"
          stacked
        >
          <div class="password-row">
            <input v-model="mqttPassword" type="password" autocomplete="off" />
            <SsButton variant="secondary" @click="saveMqttPassword">{{ t('common.save') }}</SsButton>
          </div>
          <SsFeedback :feedback="passwordFeedback.feedback.value" />
        </SettingRow>

        <SettingRow :label="t('system.mqttBaseTopic')" :hint="t('system.mqttBaseTopicHint')" stacked>
          <input
            type="text"
            autocapitalize="off"
            autocomplete="off"
            spellcheck="false"
            :value="cfg.mqtt.baseTopic"
            @change="store.patch((d) => (d.mqtt.baseTopic = ($event.target as HTMLInputElement).value))"
          />
        </SettingRow>

        <SettingRow :label="t('system.mqttDiscovery')" :hint="t('system.mqttDiscoveryHint')">
          <ToggleSwitch
            :model-value="cfg.mqtt.discovery"
            :label="t('system.mqttDiscovery')"
            @update:model-value="(v) => store.patch((d) => (d.mqtt.discovery = v))"
          />
        </SettingRow>

        <SettingRow v-if="cfg.mqtt.discovery" :label="t('system.mqttDiscoveryPrefix')" stacked>
          <input
            type="text"
            autocapitalize="off"
            autocomplete="off"
            spellcheck="false"
            :value="cfg.mqtt.discoveryPrefix"
            @change="store.patch((d) => (d.mqtt.discoveryPrefix = ($event.target as HTMLInputElement).value))"
          />
        </SettingRow>

        <!-- Verbindungszustand und Neuverbinden. Der Knopf erspart nach
             einem korrigierten Tippfehler den Umweg über den Schalter. -->
        <div class="mqtt-state">
          <div class="state-line" :class="{ ok: mqtt.connected }">
            <span class="dot" />
            <span>
              {{ mqtt.connected ? t('system.mqttConnected') : t('system.mqttDisconnected') }}
            </span>
          </div>
          <span class="spacer" />
          <SsFeedback :feedback="reconnectFeedback.feedback.value" />
          <SsButton variant="secondary" :busy="mqttReconnecting" @click="reconnectMqtt">
            {{ mqttReconnecting ? t('system.mqttReconnecting') : t('system.mqttReconnect') }}
          </SsButton>
        </div>

        <p v-if="!mqtt.connected && mqtt.lastError" class="mqtt-error">
          {{ mqtt.lastError }}
        </p>
      </template>
    </section>

    <section>
      <h3 class="ss-label">{{ t('system.config') }}</h3>
      <div class="buttons">
        <SsButton variant="secondary" @click="exportConfig">{{ t('system.export') }}</SsButton>
        <SsButton variant="secondary" @click="importConfig">{{ t('system.import') }}</SsButton>
        <SsFeedback :feedback="configFeedback.feedback.value" />
      </div>
    </section>

    <!-- E-45: Der Rahmen wird von Android abgeraeumt, sobald er nicht mehr im
         Vordergrund ist -- Kamera, Videoanruf, eine andere App. Am Geraet
         gemessen, dreimal an einem Tag. Beschlossen wurde, das Verhalten zu
         belassen und es hier zu sagen, statt es jemanden vor einem dunklen
         Rahmen selbst herausfinden zu lassen. Reine Anzeige, keine Logik. -->
    <section>
      <h3 class="ss-label">{{ t('system.longRun') }}</h3>
      <p class="dim">{{ t('system.longRunHint') }}</p>
    </section>

    <section class="about">
      <div class="ss-wordmark">{{ t('app.name') }}</div>
      <div v-if="version" class="version-row">
        <p class="dim">{{ t('system.version', { version }) }}</p>
        <SsButton variant="link" @click="showWhatsNew = true">
          {{ t('whatsNew.button') }}
        </SsButton>
      </div>
      <div class="version-row">
        <p class="dim">{{ t('system.license') }}</p>
        <SsButton variant="link" @click="showLicenses = true">
          {{ t('licenses.button') }}
        </SsButton>
      </div>
    </section>

    <WhatsNewModal
      v-if="showWhatsNew"
      :releases="manualWhatsNewReleases"
      @close="showWhatsNew = false"
    />

    <LicensesModal v-if="showLicenses" @close="showLicenses = false" />
  </div>
</template>

<style scoped>
/* ── Speicher, Datenbank, Diagnose (Wartung F9–F11) ─────────────────────── */

.breakdown {
  display: flex;
  flex-wrap: wrap;
  gap: var(--ss-space-3);
  margin: var(--ss-space-2) 0;
}

.breakdown .col {
  flex: 1 1 260px;
  min-width: 0;
}

.breakdown ul {
  list-style: none;
  margin: 6px 0 0;
  padding: 0;
  font-size: var(--ss-fs-m);
}

.breakdown li {
  display: flex;
  gap: 10px;
  padding: 3px 0;
}

/* Die Beschriftung darf kuerzen, die Zahlen nie — sonst stuende dort „1,2…" */
.breakdown .label {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.breakdown .count,
.breakdown .bytes {
  flex: 0 0 auto;
  font-variant-numeric: tabular-nums;
  color: var(--ss-text-dim);
}

.db-result {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 12px;
  margin: 0 0 12px;
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
}

/* Ohne diese Regel stand der Bericht inline unter der Schaltflaeche — am
   Geraet ausserhalb des sichtbaren Bereichs, und ich hielt ihn zweimal fuer
   nicht erzeugt. Die Klasse gibt es in `SourceDialog` schon, Stile sind aber
   je Komponente gekapselt und werden nicht mitgeerbt. */
.backdrop {
  position: fixed;
  inset: 0;
  z-index: 40;
  display: grid;
  place-items: center;
  padding: var(--ss-space-2);
  background: var(--ss-dialog-scrim);
}

.report {
  width: min(760px, 100%);
  max-height: 100%;
  display: flex;
  flex-direction: column;
  gap: var(--ss-space-2);
  padding: var(--ss-space-3);
  border: 1px solid var(--ss-border);
  border-radius: var(--ss-radius-lg);
  background: var(--ss-surface);
  box-shadow: var(--ss-shadow-dialog);
}

/* Der Bericht ist Fliesstext in fester Breite — umgebrochen waere die
   Spaltenausrichtung hin, und die traegt hier die Lesbarkeit. */
.report pre {
  margin: 0;
  overflow: auto;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: var(--ss-fs-s);
  line-height: 1.45;
  white-space: pre;
}

.report .actions {
  display: flex;
  align-items: center;
  gap: var(--ss-space-1);
}

.spacer {
  flex-grow: 1;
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

.usage {
  display: flex;
  justify-content: space-between;
  padding: var(--ss-space-2) 0 var(--ss-space-1);
  font-size: var(--ss-fs-m);
  color: var(--ss-text-body);
}

.dim {
  color: var(--ss-text-dim);
  font-size: var(--ss-fs-m);
}

.narrow {
  width: 160px;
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

.cache-size-control {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 4px;
}

.volume-space {
  font-size: var(--ss-fs-s);
  font-variant-numeric: tabular-nums;
}

.missing-sd-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: var(--ss-space-2);
  padding: 12px 14px;
  margin-bottom: var(--ss-space-2);
  border: 1px solid var(--ss-error);
  border-radius: var(--ss-radius-md);
  background: color-mix(in srgb, var(--ss-error) 10%, transparent);
}

.missing-sd-text strong {
  display: block;
  color: var(--ss-error);
  margin-bottom: 2px;
}

.missing-sd-text p {
  margin: 0;
  font-size: var(--ss-fs-s);
  color: var(--ss-text-body);
}

.volume-cards {
  display: flex;
  flex-wrap: wrap;
  gap: var(--ss-space-1);
}

.volume-card {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  min-width: 180px;
  padding: 10px 14px;
  border: 1px solid var(--ss-border);
  border-radius: var(--ss-radius-md);
  background: var(--ss-surface);
  color: var(--ss-text-body);
  text-align: left;
  cursor: pointer;
}

.volume-card.active {
  border-color: var(--ss-accent);
  background: color-mix(in srgb, var(--ss-accent) 12%, var(--ss-surface));
}

.volume-card:disabled {
  cursor: default;
  opacity: 0.85;
}

.volume-name {
  font-weight: 600;
  font-size: var(--ss-fs-m);
}

.volume-meta {
  font-size: var(--ss-fs-s);
  color: var(--ss-text-dim);
  font-variant-numeric: tabular-nums;
}

.move-progress {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: var(--ss-space-2);
}

.move-progress-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--ss-space-2);
}

.move-bar {
  width: 100%;
  height: 8px;
}

.buttons {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--ss-space-1);
  padding-top: var(--ss-space-2);
}

.password-row {
  display: flex;
  gap: var(--ss-space-1);
}

.mqtt-state {
  display: flex;
  align-items: center;
  gap: var(--ss-space-2);
  padding-top: var(--ss-space-1);
}

.mqtt-error {
  padding-top: 6px;
  font-size: var(--ss-fs-m);
  line-height: 1.4;
  color: var(--ss-error);
  /* Broker-Fehlermeldungen sind manchmal lang und ohne Leerzeichen. */
  overflow-wrap: anywhere;
}

.state-line {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
}

.state-line .dot {
  width: 8px;
  height: 8px;
  border-radius: var(--ss-radius-pill);
  background: var(--ss-toggle-knob-off);
}

.state-line.ok {
  color: var(--ss-text-accent);
}

.state-line.ok .dot {
  background: var(--ss-accent);
}

.about {
  padding-top: var(--ss-space-1);
  opacity: 0.8;
}

.about .ss-wordmark {
  font-size: var(--ss-fs-xl);
  margin-bottom: 6px;
}

.version-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--ss-space-2);
}
</style>
