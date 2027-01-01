<script setup lang="ts">
/**
 * „Was ist neu?"-Dialog nach App-Updates und auf Abruf in den Einstellungen.
 *
 * Bilderrahmen-sicher: schließt auf Knopf, Escape, Backdrop-Klick und nach
 * 60 Sekunden ohne Interaktion automatisch, damit ein unbeaufsichtigter Rahmen
 * nach einem Play-Store-Auto-Update nie hinter dem Dialog hängen bleibt.
 */
import { nextTick, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import SsButton from './SsButton.vue'
import type { ReleaseNote } from '@/lib/whatsNew'

const props = withDefaults(
  defineProps<{
    releases: readonly ReleaseNote[]
    autoCloseMs?: number
  }>(),
  { autoCloseMs: 60_000 },
)

const emit = defineEmits<{ close: [] }>()

const { t } = useI18n()
const panel = ref<HTMLElement | null>(null)
let closeTimer: ReturnType<typeof setTimeout> | null = null

function resetAutoClose() {
  if (closeTimer) clearTimeout(closeTimer)
  closeTimer = setTimeout(() => emit('close'), props.autoCloseMs)
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') emit('close')
}

onMounted(async () => {
  resetAutoClose()
  window.addEventListener('keydown', onKeyDown)
  await nextTick()
  panel.value?.focus()
})

onUnmounted(() => {
  if (closeTimer) clearTimeout(closeTimer)
  window.removeEventListener('keydown', onKeyDown)
})
</script>

<template>
  <div
    class="backdrop"
    @pointerdown.stop="resetAutoClose"
    @pointerup.stop
    @click.self="emit('close')"
  >
    <div
      ref="panel"
      class="panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby="ss-whats-new-title"
      tabindex="-1"
    >
      <header class="header">
        <h2 id="ss-whats-new-title" class="title">{{ t('whatsNew.title') }}</h2>
        <span v-if="releases.length === 1" class="badge">
          {{ t('whatsNew.versionHeading', { version: releases[0].version }) }}
        </span>
      </header>

      <div class="body ss-scroll" @scroll="resetAutoClose">
        <section
          v-for="release in releases"
          :key="release.version"
          class="release"
        >
          <h3 v-if="releases.length > 1" class="ss-label release-heading">
            {{ t('whatsNew.versionHeading', { version: release.version }) }}
          </h3>
          <ul class="list">
            <li v-for="item in release.items" :key="item.titleKey" class="item">
              <div class="item-title">{{ t(item.titleKey) }}</div>
              <p class="item-body">{{ t(item.bodyKey) }}</p>
            </li>
          </ul>
        </section>
      </div>

      <footer class="footer">
        <span class="hint">{{ t('whatsNew.autoCloseHint') }}</span>
        <SsButton variant="primary" @click="emit('close')">
          {{ t('whatsNew.close') }}
        </SsButton>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  z-index: 55;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--ss-space-3);
  background: var(--ss-dialog-scrim);
}

.panel {
  display: flex;
  flex-direction: column;
  width: min(560px, 100%);
  max-height: min(640px, 88vh);
  background: var(--ss-surface);
  color: var(--ss-text);
  border: 1px solid var(--ss-border);
  border-radius: var(--ss-radius-lg);
  box-shadow: var(--ss-shadow-dialog);
  outline: none;
  overflow: hidden;
}

.header {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--ss-space-2);
  padding: var(--ss-space-3) var(--ss-space-3) var(--ss-space-2);
  border-bottom: 1px solid var(--ss-border-soft);
}

.title {
  margin: 0;
  font-family: var(--ss-font-display);
  font-size: var(--ss-fs-xl);
  font-weight: 400;
  line-height: 1.25;
  color: var(--ss-text);
}

.badge {
  flex-shrink: 0;
  font-size: var(--ss-fs-s);
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--ss-accent);
}

.body {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding: var(--ss-space-2) var(--ss-space-3);
  display: flex;
  flex-direction: column;
  gap: var(--ss-space-3);
}

.release-heading {
  display: block;
  margin: 0 0 var(--ss-space-1);
  color: var(--ss-accent);
}

.list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--ss-space-2);
}

.item {
  position: relative;
  padding-left: var(--ss-space-2);
}

.item::before {
  content: '';
  position: absolute;
  left: 0;
  top: 8px;
  width: 6px;
  height: 6px;
  border-radius: var(--ss-radius-pill);
  background: var(--ss-accent);
}

.item-title {
  font-size: var(--ss-fs-l);
  font-weight: 500;
  line-height: 1.35;
  color: var(--ss-text-strong);
}

.item-body {
  margin: 4px 0 0;
  font-size: var(--ss-fs-m);
  line-height: 1.5;
  color: var(--ss-text-dim);
}

.footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--ss-space-2);
  padding: var(--ss-space-2) var(--ss-space-3);
  border-top: 1px solid var(--ss-border-soft);
}

.hint {
  font-size: var(--ss-fs-s);
  color: var(--ss-text-dim);
}
</style>
