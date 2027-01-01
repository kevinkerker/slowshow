<script setup lang="ts">
/**
 * Eine Quelle in der Liste (Artboard S1, Maße nach `Thema-Dunkel-Quellen`).
 *
 * Symbol, Name, Statuszeile und Schalter — der Schalter steuert direkt, ob die
 * Quelle in die Diashow einfließt (FA-25).
 */
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import SsFeedback from './SsFeedback.vue'
import SsIconButton from './SsIconButton.vue'
import ToggleSwitch from './ToggleSwitch.vue'
import { formatRelativeTime } from '@/lib/format'
import { selectionOf, summaryOf } from '@/lib/subfolders'
import type { FeedbackState } from '@/composables/useFeedback'
import type { Source, SyncProgress } from '@/lib/types'

const props = defineProps<{
  source: Source
  photoCount: number
  videoCount?: number
  syncing: boolean
  syncingPath?: string
  /** Zwischenstand, wenn diese Quelle gerade laeuft. */
  progress?: SyncProgress | null
  /**
   * Fehler des letzten Laufs, bis der naechste gelingt.
   *
   * Steht dauerhaft unter der Statuszeile statt als Hinweis, der nach
   * Sekunden verschwindet: der Fall, um den es geht — eine Ordnerfreigabe,
   * die nach der Neuinstallation fehlt (E-40) — faellt sonst erst auf, wenn
   * jemand sich wundert, warum ein Ordner leer bleibt.
   */
  error?: string | null
  /**
   * Ergebnis des letzten Abgleichs von Hand (E-62).
   *
   * Steht in der Karte, weil dort der Auslöser sitzt; vorher erschien es unter
   * der Liste, weit weg von der Quelle, um die es ging.
   */
  feedback?: Readonly<FeedbackState> | null
  /**
   * Angeschaltete Unterordner, die der letzte Abgleich nicht fand (E-70).
   *
   * Leise Hinweiszeile statt Fehlerrot: die übrigen Bilder laufen weiter,
   * aber ein umbenannter Ordner soll nicht still 0 Fotos ergeben.
   */
  missing?: string[]
}>()

const emit = defineEmits<{
  toggle: [enabled: boolean]
  edit: []
  sync: []
  remove: []
}>()

const { t } = useI18n()

const enabled = computed({
  get: () => props.source.enabled,
  set: (v: boolean) => emit('toggle', v),
})

/**
 * Statuszeile — im Entwurf trägt jede Quelle eine andere Information:
 * lokal die Anzahl, das NAS den letzten Sync, Nextcloud den Preview-Hinweis.
 * Hier zusammengesetzt aus dem, was für die jeweilige Quelle zutrifft.
 */
const status = computed(() => {
  if (props.syncing) {
    // Entfernte Quellen melden Zaehlerstaende, lokale den aktuellen Pfad.
    if (props.progress && props.progress.total > 0) {
      return `${t('sources.syncProgress', {
        done: props.progress.done,
        total: props.progress.total,
      })} · ${shortPath(props.progress.current)}`
    }
    if (props.syncingPath) return t('sources.scanning', { path: shortPath(props.syncingPath) })
    return props.progress ? t('sources.syncListing') : t('sources.syncing')
  }

  const parts: string[] = []
  const kind = props.source.kind

  const videos = Math.min(props.videoCount ?? 0, props.photoCount)
  const photos = props.photoCount - videos
  const mediaLabel = (cached: boolean): string => {
    const chunks: string[] = []
    if (photos > 0 || videos === 0) {
      chunks.push(t(cached ? 'sources.photosCached' : 'sources.photos', { n: photos }, photos))
    }
    if (videos > 0) {
      chunks.push(t(cached ? 'sources.videosCached' : 'sources.videos', { n: videos }, videos))
    }
    return chunks.join(' · ')
  }

  if (kind.type === 'local') {
    parts.push(mediaLabel(false))
    parts.push(t('sources.localFolder'))
  } else if (kind.type === 'mail') {
    // Eigener Zweig: vorher fiel das Postfach in den Sonst-Zweig und gab sich
    // am Geraet als „NAS · WebDAV" aus. Die Bezeichnung der Quellenart steht
    // zuerst, dahinter die Angaben, die im Betrieb zaehlen.
    parts.push(t('sources.mailbox'))
    parts.push(mediaLabel(true))
    parts.push(syncedText())
  } else {
    parts.push(kind.type === 'nextcloud' ? t('sources.nextcloud') : t('sources.nas'))
    parts.push(syncedText())
    parts.push(mediaLabel(true))
    if (kind.type === 'nextcloud' && kind.usePreviewApi) {
      parts.push(t('sources.previewActive'))
    }
  }

  const filter = filterText()
  if (filter) parts.push(filter)
  if (!props.source.enabled) parts.push(t('sources.excludedFromShow'))
  return parts.join(' · ')
})

/** Kurzangabe zur Auswahl der Unterordner (E-70), `null` ohne Filter. */
function filterText(): string | null {
  const kind = props.source.kind.type
  if (kind !== 'local' && kind !== 'webDav') return null
  const summary = summaryOf(selectionOf(props.source))
  if (!summary) return null
  return summary.kind === 'excluded'
    ? t('sources.subfoldersExcluded', { n: summary.n }, summary.n)
    : t('sources.subfoldersSelected', { n: summary.n }, summary.n)
}

const missingText = computed(() => {
  const list = props.missing ?? []
  if (list.length === 0) return ''
  const names = list.map((name) => t('sources.quoted', { name })).join(', ')
  return t('sources.subfoldersMissing', { names })
})

/**
 * Stand des letzten Abrufs als fertiger Satzteil.
 *
 * Ohne Zeitstempel steht dort „noch nie synchronisiert" — ein vollstaendiger
 * Ausdruck, der sich nicht noch einmal in „zuletzt synchronisiert {when}"
 * stecken laesst. Genau das tat die Karte vorher und schrieb „zuletzt
 * synchronisiert noch nie synchronisiert".
 */
function syncedText(): string {
  if (props.source.lastSync == null) return t('sources.neverSynced')
  return t('sources.lastSync', {
    when: formatRelativeTime(props.source.lastSync, new Date(), t),
  })
}

/** Lange Pfade auf das Wesentliche kuerzen — die Zeile ist einzeilig. */
function shortPath(path: string): string {
  const name = path.split('/').pop() ?? path
  return name.length > 40 ? `${name.slice(0, 37)}…` : name
}

/** Anteil des Fortschritts fuer den Balken, 0..1. */
const fraction = computed(() => {
  const p = props.progress
  if (!props.syncing || !p || p.total === 0) return 0
  return Math.min(1, p.done / p.total)
})

const iconPath = computed(() => {
  switch (props.source.kind.type) {
    // Ordner
    case 'local':
      return 'M3 7 L3 18 A2 2 0 0 0 5 20 L19 20 A2 2 0 0 0 21 18 L21 9 A2 2 0 0 0 19 7 L12 7 L10 4.5 L5 4.5 A2 2 0 0 0 3 6.5 Z'
    // Wolke
    case 'nextcloud':
      return 'M7 18 A4 4 0 0 1 7 10 A5.5 5.5 0 0 1 17.5 11.5 A3.5 3.5 0 0 1 17 18 Z'
    // Briefumschlag. Ohne diesen Fall blieb beim Postfach ein leeres
    // Symbolfeld stehen — am Geraet als dunkles Quadrat zu sehen.
    case 'mail':
      return 'M3 7 A2 2 0 0 1 5 5 L19 5 A2 2 0 0 1 21 7 L21 17 A2 2 0 0 1 19 19 L5 19 A2 2 0 0 1 3 17 Z M3.6 6.4 L12 13 L20.4 6.4'
    default:
      return ''
  }
})
</script>

<template>
  <div class="card" :class="{ dimmed: !source.enabled }">
    <div class="icon">
      <!-- NAS: zwei gestapelte Einschübe, wie im Entwurf. -->
      <svg
        v-if="source.kind.type === 'webDav'"
        width="22"
        height="22"
        viewBox="0 0 24 24"
        fill="none"
        stroke="var(--ss-accent)"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        <rect x="4" y="4" width="16" height="7" rx="1.5" />
        <rect x="4" y="13" width="16" height="7" rx="1.5" />
        <path d="M7.5 7.5 L7.5 7.51 M7.5 16.5 L7.5 16.51" />
      </svg>
      <svg
        v-else
        width="22"
        height="22"
        viewBox="0 0 24 24"
        fill="none"
        stroke="var(--ss-accent)"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        <path :d="iconPath" />
      </svg>
    </div>

    <div class="body">
      <div class="name">{{ source.name }}</div>
      <div class="status">{{ status }}</div>
      <div v-if="error && !syncing" class="status-error">{{ error }}</div>
      <div v-else-if="missingText && !syncing" class="status-hint">{{ missingText }}</div>
      <SsFeedback v-if="!syncing" :feedback="feedback ?? null" />
      <!-- Schmaler Balken statt Zahlenkolonne: zeigt auf einen Blick, ob es
           vorangeht (der eigentliche Zweck waehrend eines langen Laufs). -->
      <div v-if="syncing" class="progress">
        <div class="progress-fill" :class="{ indeterminate: fraction === 0 }" :style="fraction > 0 ? { width: `${fraction * 100}%` } : undefined" />
      </div>
    </div>

    <div class="actions">
      <SsIconButton class="action-sync" :label="t('sources.syncNow')" :busy="syncing" @click="emit('sync')">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="M20 11 A8 8 0 1 0 18.5 16" />
          <path d="M20 5 L20 11 L14.5 11" />
        </svg>
      </SsIconButton>

      <SsIconButton class="action-edit" :label="t('sources.edit')" @click="emit('edit')">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="M4 20 L4 16 L16 4 L20 8 L8 20 Z" />
        </svg>
      </SsIconButton>

      <span class="spacer" aria-hidden="true" />
      <ToggleSwitch v-model="enabled" :label="source.name" />
    </div>
  </div>
</template>

<style scoped>
.status-error {
  font-size: var(--ss-fs-m);
  color: var(--ss-error);
}

.status-hint {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-muted);
}

.card {
  display: flex;
  align-items: center;
  gap: var(--ss-space-2);
  padding: 20px var(--ss-space-3);
  border: 1px solid var(--ss-border);
  border-radius: var(--ss-radius-md);
  background: var(--ss-surface);
  transition: opacity var(--ss-transition);
}

/* Abgeschaltete Quellen bleiben lesbar, treten aber zurück. */
.card.dimmed {
  opacity: 0.62;
}

.icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 48px;
  height: 48px;
  flex-shrink: 0;
  border-radius: var(--ss-radius-md);
  background: var(--ss-surface-accent);
}

.body {
  display: flex;
  flex-direction: column;
  gap: 4px;
  flex-grow: 1;
  min-width: 0;
}

.name {
  font-size: var(--ss-fs-l);
  font-weight: 500;
  color: var(--ss-text-strong);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.progress {
  height: 2px;
  margin-top: 6px;
  border-radius: var(--ss-radius-pill);
  background: var(--ss-border-strong);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  background: var(--ss-accent);
  transition: width var(--ss-transition);
}

/* Solange die Gesamtzahl unbekannt ist (Quelle wird noch gelistet), laeuft
   ein Streifen — sonst stuende der Balken minutenlang auf null. */
.progress-fill.indeterminate {
  width: 35%;
  animation: sweep 1.4s ease-in-out infinite;
}

@keyframes sweep {
  0% { transform: translateX(-100%); }
  100% { transform: translateX(340%); }
}

.status {
  font-size: var(--ss-fs-m);
  color: var(--ss-text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.actions {
  display: flex;
  align-items: center;
  gap: var(--ss-space-1);
  flex-shrink: 0;
}

/* Etwas Luft zwischen den Knöpfen und dem Schalter: das eine löst etwas aus,
   das andere ist ein Zustand. */
.spacer {
  width: var(--ss-space-1);
}
</style>
