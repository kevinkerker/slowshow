<script setup lang="ts">
/**
 * Quellenverwaltung (Artboard S1).
 *
 * Liste, Hinzufügen-Feld und die Cache-Fußzeile — genau der Aufbau aus dem
 * Entwurf.
 */
import { computed, onBeforeUnmount, ref, shallowReactive, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import SourceCard from '../SourceCard.vue'
import SourceDialog from '../SourceDialog.vue'
import { confirmAction } from '@/composables/useConfirm'
import { useFeedback, type Feedback } from '@/composables/useFeedback'
import { useConfigStore } from '@/stores/config'
import * as api from '@/lib/api'
import { formatBytes } from '@/lib/format'
import { localeTag } from '@/lib/i18n'
import type { Source, SyncReport } from '@/lib/types'

const props = defineProps<{
  /**
   * Quelle, die beim Betreten des Bereichs sofort geoeffnet wird.
   *
   * Der Bild-Browser verweist so auf die Freigabeliste im Postfach-Dialog
   * (E-32). Der Wert kommt aus `SettingsView`.
   */
  openSourceId?: string | null
}>()

const { t } = useI18n()
const store = useConfigStore()

const dialogOpen = ref(false)
const editing = ref<Source | null>(null)
const saveError = ref('')
const rescanBusy = ref(false)
const rescanNote = ref('')

async function rescanMetadata() {
  if (rescanBusy.value) return
  rescanBusy.value = true
  rescanNote.value = ''
  try {
    const count = await api.rescanMetadata()
    rescanNote.value =
      count > 0
        ? t('sources.rescanStarted', { n: count })
        : t('sources.rescanNone')
  } catch (e) {
    rescanNote.value = String(e)
  } finally {
    rescanBusy.value = false
  }
}

/**
 * Rückmeldung je Quelle (E-62). Erst beim ersten Abgleich angelegt; laufen
 * mehrere Quellen nacheinander (E-43), behält jede ihr eigenes Ergebnis.
 */
const feedbacks = shallowReactive(new Map<string, Feedback>())

function feedbackFor(id: string): Feedback {
  let entry = feedbacks.get(id)
  if (!entry) {
    entry = useFeedback()
    feedbacks.set(id, entry)
  }
  return entry
}

onBeforeUnmount(() => feedbacks.forEach((f) => f.dispose()))

const stats = computed(() => store.stats)
const locale = computed(() => localeTag(store.config?.language ?? 'auto'))

const cacheFill = computed(() => {
  if (!stats.value || stats.value.maxBytes === 0) return 0
  return Math.min(100, (stats.value.bytes / stats.value.maxBytes) * 100)
})

const cacheFull = computed(() => {
  if (!stats.value || stats.value.maxBytes === 0) return false
  return stats.value.bytes >= stats.value.maxBytes && (stats.value.reclaimableBytes ?? 0) === 0
})

// `immediate`, weil der Bereich erst beim Wechsel eingehaengt wird: ein
// Wechsel *auf* diesen Bereich mit gesetzter Id feuert sonst nie.
watch(
  () => props.openSourceId,
  (id) => {
    if (!id) return
    const source = store.sources.find((s) => s.id === id)
    if (source) openEdit(source)
  },
  { immediate: true },
)

function openAdd() {
  editing.value = null
  saveError.value = ''
  dialogOpen.value = true
}

function openEdit(source: Source) {
  editing.value = source
  saveError.value = ''
  dialogOpen.value = true
}

/** Hat sich etwas geändert, das andere Bilder holt oder abräumt (E-86)? */
function needsSyncAfterEdit(before: Source, after: Source, passwordChanged: boolean): boolean {
  if (passwordChanged) return true
  if (JSON.stringify(before.kind) !== JSON.stringify(after.kind)) return true
  if (JSON.stringify(before.subfolders) !== JSON.stringify(after.subfolders)) return true
  if (JSON.stringify(before.excludedSubfolders) !== JSON.stringify(after.excludedSubfolders)) {
    return true
  }
  if (before.includeRoot !== after.includeRoot) return true
  if (before.includeNewSubfolders !== after.includeNewSubfolders) return true
  if ((before.includeVideos ?? null) !== (after.includeVideos ?? null)) return true
  if (before.minWidth !== after.minWidth || before.minHeight !== after.minHeight) return true
  return false
}

async function onSave(source: Source, password: string | undefined) {
  saveError.value = ''
  try {
    const before = store.sources.find((s) => s.id === source.id)
    if (before) await store.updateSource(source, password)
    else await store.addSource(source, password)
    dialogOpen.value = false
    const shouldSync =
      source.enabled &&
      (!before || needsSyncAfterEdit(before, source, Boolean(password && password.length > 0)))
    if (shouldSync) void sync(source)
  } catch (e) {
    // Ohne diesen Zweig blieb der Dialog bei einem Fehler einfach offen
    // stehen — ohne Meldung, ohne Hinweis, was schiefging.
    saveError.value = e instanceof Error ? e.message : String(e)
  }
}

async function toggle(source: Source, enabled: boolean) {
  await store.updateSource({ ...source, enabled })
}

/** Rückfrage vor dem Entfernen (E-59). */
function askRemove(source: Source): Promise<boolean> {
  return confirmAction(
    t('sources.removeTitle', { name: source.name }),
    t('sources.removeBody'),
    t('sourceForm.removeSource'),
  )
}

async function remove(source: Source) {
  if (!(await askRemove(source))) return
  await store.removeSource(source.id)
}

/** Loeschen aus dem Dialog heraus. */
async function onRemove(id: string) {
  const source = store.sources.find((s) => s.id === id)
  if (!source) return
  if (!(await askRemove(source))) return
  try {
    await store.removeSource(id)
    dialogOpen.value = false
  } catch (e) {
    saveError.value = e instanceof Error ? e.message : String(e)
  }
}

async function sync(source: Source) {
  const report = await store.syncSource(source.id)
  const feedback = feedbackFor(source.id)
  const result = describe(report)
  if (result.failed) feedback.error(result.text)
  else feedback.ok(result.text)
}

/** Ergebnis eines Sync-Laufs in einem Satz. */
function describe(report: SyncReport | null): { text: string; failed: boolean } {
  if (!report) {
    return store.error
      ? { text: t('sources.syncFailed', { error: store.error }), failed: true }
      : { text: '', failed: false }
  }
  if (report.error) return { text: t('sources.syncFailed', { error: report.error }), failed: true }
  if (report.truncated) return { text: t('sources.syncTruncated'), failed: false }
  // Nichts abgelegt, aber etwas gescheitert: das ist ein Fehler und bleibt
  // stehen (E-62), samt erstem Grund. Als verblassende Erfolgsmeldung sah ein
  // Tester nur "Keine Aenderungen · 1387 fehlgeschlagen" (E-69).
  if (report.failed > 0 && report.added + report.updated === 0) {
    const n = report.failed
    return {
      text: report.firstFailure
        ? t('sources.syncAllFailed', { n, reason: report.firstFailure })
        : t('sources.syncFailedCount', { n }),
      failed: true,
    }
  }
  const parts: string[] = []
  if (report.added + report.updated + report.removed === 0) {
    parts.push(t('sources.syncNothing'))
  } else {
    parts.push(
      t('sources.syncResult', {
        added: report.added,
        updated: report.updated,
        removed: report.removed,
      }),
    )
  }
  // Uebersprungene und fehlgeschlagene Dateien mit ausweisen. Ohne das meldete
  // ein Lauf, bei dem jede einzelne Datei scheiterte, froehlich
  // "Keine Aenderungen" — genau so blieb der IPC-Fehler lange unbemerkt.
  if (report.skipped > 0) parts.push(t('sources.syncSkipped', { n: report.skipped }))
  if (report.failed > 0) parts.push(t('sources.syncFailedCount', { n: report.failed }))
  return { text: parts.join(' · '), failed: false }
}
</script>

<template>
  <div class="pane">
    <div class="list ss-scroll">
      <SourceCard
        v-for="source in store.sources"
        :key="source.id"
        :source="source"
        :photo-count="store.counts[source.id] ?? 0"
        :video-count="store.videoCounts[source.id] ?? 0"
        :syncing="store.isSyncing(source.id)"
        :progress="store.progressFor(source.id)"
        :error="store.errorFor(source.id)"
        :missing="store.missingFor(source.id)"
        :feedback="feedbacks.get(source.id)?.feedback.value ?? null"
        @toggle="(v) => toggle(source, v)"
        @edit="openEdit(source)"
        @sync="sync(source)"
        @remove="remove(source)"
      />

      <p v-if="store.sources.length === 0" class="empty">{{ t('sources.empty') }}</p>

      <button class="add" @click="openAdd">
        <svg width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round">
          <path d="M10 4 L10 16 M4 10 L16 10" />
        </svg>
        <span>{{ t('sources.add') }}</span>
      </button>

      <div v-if="store.sources.length > 0" class="rescan-row">
        <button type="button" class="rescan-btn" :disabled="rescanBusy" @click="rescanMetadata">
          {{ t('sources.rescanMetadata') }}
        </button>
        <span v-if="rescanNote" class="rescan-note">{{ rescanNote }}</span>
      </div>
    </div>

    <!-- Fußzeile mit Cache-Auslastung, wie im Entwurf. -->
    <div v-if="cacheFull" class="cache-full-banner" role="alert">
      {{ t('system.cacheFullWarning') }}
    </div>
    <footer v-if="stats" class="cache">
      <span class="cache-text">
        {{ t('system.cacheUsage', {
          used: formatBytes(stats.bytes, locale),
          total: formatBytes(stats.maxBytes, locale),
        }) }}
      </span>
      <span class="bar">
        <span class="fill" :class="{ full: cacheFull }" :style="{ width: `${cacheFill}%` }" />
      </span>
      <span class="cache-text">
        {{ t('system.prefetch') }}: {{ store.config?.cache.prefetchCount ?? 0 }}
      </span>
    </footer>

    <SourceDialog
      v-if="dialogOpen"
      :source="editing"
      :save-error="saveError"
      :global-videos-enabled="store.config?.includeVideos ?? false"
      @save="onSave"
      @remove="onRemove"
      @cancel="dialogOpen = false"
    />
  </div>
</template>

<style scoped>
.pane {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.list {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding-bottom: 14px;
  flex-grow: 1;
  min-height: 0;
  padding-bottom: 8px;
}

.empty {
  padding: var(--ss-space-4) 0;
  text-align: center;
  font-size: var(--ss-fs-l);
  color: var(--ss-text-dim);
}

.add {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  min-height: 64px;
  flex-shrink: 0;
  border: 1px dashed var(--ss-border-dashed);
  border-radius: var(--ss-radius-md);
  color: var(--ss-text-muted);
  font-size: var(--ss-fs-l);
  font-weight: 500;
  transition: color var(--ss-transition), border-color var(--ss-transition);
}

.add:active {
  color: var(--ss-accent);
  border-color: var(--ss-accent);
}

.rescan-row {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.rescan-btn {
  padding: 8px 14px;
  border-radius: var(--ss-radius-sm);
  border: 1px solid var(--ss-border);
  background: transparent;
  color: var(--ss-text-muted);
  font-size: var(--ss-fs-m);
  cursor: pointer;
}

.rescan-btn:disabled {
  opacity: 0.5;
  cursor: default;
}

.rescan-note {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
}

.cache-full-banner {
  margin-top: var(--ss-space-2);
  padding: 10px 14px;
  border-radius: var(--ss-radius-sm);
  border: 1px solid var(--ss-danger, #c44);
  background: color-mix(in srgb, var(--ss-danger, #c44) 10%, transparent);
  color: var(--ss-text);
  font-size: var(--ss-fs-m);
  line-height: 1.4;
}

.cache {
  display: flex;
  align-items: center;
  gap: var(--ss-space-2);
  margin-top: auto;
  padding-top: var(--ss-space-2);
  border-top: 1px solid var(--ss-border-soft);
  flex-shrink: 0;
}

.cache-text {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
  white-space: nowrap;
}

.bar {
  flex-grow: 1;
  height: 3px;
  border-radius: var(--ss-radius-pill);
  background: var(--ss-border);
  overflow: hidden;
}

.fill {
  display: block;
  height: 100%;
  background: var(--ss-accent);
  transition: width var(--ss-transition);
}

.fill.full {
  background: var(--ss-danger, #c44);
}
</style>
