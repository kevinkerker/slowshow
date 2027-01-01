<script setup lang="ts">
/**
 * In-App-Ansicht der Drittlizenzen und Attributionen (E-100).
 *
 * Lädt `src/lib/licensesData.json` (erzeugt von `npm run licenses`) dynamisch,
 * damit die Paketliste das Haupt-Diashow-Bündel nicht belastet.
 */
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import SsButton from '@/components/SsButton.vue'

interface LicenseAsset {
  name: string
  license: string
  source: string
  note?: string
}

interface LicensePackage {
  name: string
  version: string
  license: string
  source?: string
}

interface LicensesPayload {
  generatedAt: string
  assets: LicenseAsset[]
  fonts: LicenseAsset[]
  android: LicenseAsset[]
  copyleft: LicensePackage[]
  rust: LicensePackage[]
  npm: LicensePackage[]
}

const emit = defineEmits<{ close: [] }>()
const { t } = useI18n()

const data = ref<LicensesPayload | null>(null)
const query = ref('')
const showPackages = ref(false)

const normalizedQuery = computed(() => query.value.trim().toLowerCase())

const filteredRust = computed(() => {
  const list = data.value?.rust ?? []
  const q = normalizedQuery.value
  if (!q) return list
  return list.filter(
    (p) => p.name.toLowerCase().includes(q) || p.license.toLowerCase().includes(q),
  )
})

const filteredNpm = computed(() => {
  const list = data.value?.npm ?? []
  const q = normalizedQuery.value
  if (!q) return list
  return list.filter(
    (p) => p.name.toLowerCase().includes(q) || p.license.toLowerCase().includes(q),
  )
})

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.stopImmediatePropagation()
    emit('close')
  }
}

onMounted(async () => {
  window.addEventListener('keydown', onKeyDown, true)
  const mod = await import('@/lib/licensesData.json')
  data.value = (mod.default ?? mod) as LicensesPayload
})

onUnmounted(() => {
  window.removeEventListener('keydown', onKeyDown, true)
})
</script>

<template>
  <div
    class="lic-backdrop"
    role="dialog"
    aria-modal="true"
    :aria-label="t('licenses.title')"
    @click.self="emit('close')"
  >
    <div class="lic-card">
      <header class="lic-header">
        <div>
          <h2 class="lic-title">{{ t('licenses.title') }}</h2>
          <p v-if="data" class="lic-sub">
            {{
              t('licenses.summary', {
                rust: data.rust.length,
                npm: data.npm.length,
                date: data.generatedAt,
              })
            }}
          </p>
        </div>
        <SsButton variant="ghost" @click="emit('close')">
          {{ t('nav.close') }}
        </SsButton>
      </header>

      <div v-if="data" class="lic-body">
        <section class="lic-section">
          <h3 class="ss-label">{{ t('licenses.dataAndModels') }}</h3>
          <ul class="lic-list">
            <li v-for="item in data.assets" :key="item.name" class="lic-item">
              <div class="lic-row">
                <span class="lic-name">{{ item.name }}</span>
                <span class="lic-badge">{{ item.license }}</span>
              </div>
              <div class="lic-source">{{ item.source }}</div>
            </li>
          </ul>
        </section>

        <section class="lic-section">
          <h3 class="ss-label">{{ t('licenses.fonts') }}</h3>
          <ul class="lic-list">
            <li v-for="item in data.fonts" :key="item.name" class="lic-item">
              <div class="lic-row">
                <span class="lic-name">{{ item.name }}</span>
                <span class="lic-badge">{{ item.license }}</span>
              </div>
              <div class="lic-source">{{ item.source }}</div>
            </li>
          </ul>
        </section>

        <section class="lic-section">
          <h3 class="ss-label">{{ t('licenses.android') }}</h3>
          <ul class="lic-list">
            <li v-for="item in data.android" :key="item.name" class="lic-item">
              <div class="lic-row">
                <span class="lic-name">{{ item.name }}</span>
                <span class="lic-badge">{{ item.license }}</span>
              </div>
              <div class="lic-source">{{ item.source }}</div>
            </li>
          </ul>
        </section>

        <section v-if="data.copyleft.length > 0" class="lic-section">
          <h3 class="ss-label">{{ t('licenses.copyleft') }}</h3>
          <p class="lic-hint">{{ t('licenses.copyleftHint') }}</p>
          <ul class="lic-list">
            <li v-for="pkg in data.copyleft" :key="`${pkg.name}@${pkg.version}`" class="lic-item">
              <div class="lic-row">
                <span class="lic-name">{{ pkg.name }} {{ pkg.version }}</span>
                <span class="lic-badge">{{ pkg.license }}</span>
              </div>
              <div v-if="pkg.source" class="lic-source">{{ pkg.source }}</div>
            </li>
          </ul>
        </section>

        <section class="lic-section">
          <div class="lic-pkg-head">
            <h3 class="ss-label">{{ t('licenses.packages') }}</h3>
            <SsButton variant="link" @click="showPackages = !showPackages">
              {{ showPackages ? t('licenses.hidePackages') : t('licenses.showPackages') }}
            </SsButton>
          </div>

          <template v-if="showPackages">
            <input
              v-model="query"
              type="search"
              class="lic-search"
              :placeholder="t('licenses.searchPlaceholder')"
            />

            <h4 class="lic-group">Rust ({{ filteredRust.length }})</h4>
            <ul class="lic-list compact">
              <li
                v-for="pkg in filteredRust"
                :key="`r-${pkg.name}@${pkg.version}`"
                class="lic-item"
              >
                <div class="lic-row">
                  <span class="lic-name">{{ pkg.name }} {{ pkg.version }}</span>
                  <span class="lic-badge">{{ pkg.license }}</span>
                </div>
              </li>
            </ul>

            <h4 class="lic-group">npm ({{ filteredNpm.length }})</h4>
            <ul class="lic-list compact">
              <li
                v-for="pkg in filteredNpm"
                :key="`n-${pkg.name}@${pkg.version}`"
                class="lic-item"
              >
                <div class="lic-row">
                  <span class="lic-name">{{ pkg.name }} {{ pkg.version }}</span>
                  <span class="lic-badge">{{ pkg.license }}</span>
                </div>
              </li>
            </ul>
          </template>
        </section>
      </div>
    </div>
  </div>
</template>

<style scoped>
.lic-backdrop {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(8, 8, 10, 0.72);
  backdrop-filter: blur(6px);
}

.lic-card {
  width: min(760px, 100%);
  max-height: 86vh;
  display: flex;
  flex-direction: column;
  background: var(--ss-surface, #17171a);
  color: var(--ss-text-body, #f2efe9);
  border: 1px solid var(--ss-border-strong, rgba(255, 255, 255, 0.14));
  border-radius: var(--ss-radius-l, 16px);
  overflow: hidden;
  box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55);
}

.lic-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 16px 20px;
  border-bottom: 1px solid var(--ss-border, rgba(255, 255, 255, 0.1));
}

.lic-title {
  margin: 0;
  font-size: var(--ss-fs-l, 18px);
  font-weight: 500;
  color: var(--ss-text-strong, #f2efe9);
}

.lic-sub {
  margin: 2px 0 0;
  font-size: var(--ss-fs-s, 12px);
  color: var(--ss-text-dim, rgba(242, 239, 233, 0.6));
}

.lic-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 20px 24px;
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.lic-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.lic-hint {
  margin: 0;
  font-size: var(--ss-fs-s, 12px);
  color: var(--ss-text-dim, rgba(242, 239, 233, 0.65));
}

.lic-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.lic-list.compact {
  gap: 4px;
}

.lic-item {
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--ss-surface-raised, rgba(255, 255, 255, 0.04));
  border: 1px solid var(--ss-border, rgba(255, 255, 255, 0.08));
}

.lic-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
}

.lic-name {
  font-size: 13px;
  font-weight: 500;
  color: var(--ss-text-strong, #f2efe9);
  word-break: break-word;
}

.lic-badge {
  font-size: 11px;
  color: var(--ss-accent, #c4a574);
  white-space: nowrap;
}

.lic-source {
  margin-top: 2px;
  font-size: 11px;
  color: var(--ss-text-dim, rgba(242, 239, 233, 0.55));
  word-break: break-all;
}

.lic-pkg-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.lic-search {
  width: 100%;
  padding: 8px 12px;
  border-radius: 8px;
  border: 1px solid var(--ss-border-strong, rgba(255, 255, 255, 0.16));
  background: var(--ss-bg, #0e0e10);
  color: var(--ss-text-strong, #f2efe9);
  font-size: 13px;
}

.lic-group {
  margin: 8px 0 4px;
  font-size: 12px;
  font-weight: 600;
  color: var(--ss-text-dim, rgba(242, 239, 233, 0.7));
}
</style>
