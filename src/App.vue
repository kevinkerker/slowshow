<script setup lang="ts">
/**
 * Wurzelkomponente.
 *
 * Verantwortlich für drei Dinge, die die ganze App betreffen:
 *  1. Konfiguration laden, bevor irgendeine Ansicht rendert
 *  2. Bildschirm wachhalten (FA-50)
 *  3. Weiches Abdunkeln über ein Overlay (FA-52, FA-53)
 *
 * Dazu hält sie den Rückfragedialog (E-59), den alle Bereiche teilen.
 */
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import SsConfirmHost from '@/components/SsConfirmHost.vue'
import WhatsNewModal from '@/components/WhatsNewModal.vue'
import { installConfirmGuard } from '@/composables/useConfirm'
import { useConfigStore } from '@/stores/config'
import { keepAwake, releaseAwake } from '@/lib/wake'
import { dimOpacity as computeDim } from '@/lib/dim'
import { retryUntilResolved } from '@/lib/retry'
import { appVersion, applyOrientation, reportDisplaySize, setFrameOrientation } from '@/lib/api'
import { checkWhatsNew, setLastSeenVersion, type ReleaseNote } from '@/lib/whatsNew'

const store = useConfigStore()
const loaded = ref(false)
const whatsNewReleases = ref<ReleaseNote[]>([])
const whatsNewVersion = ref('')

function closeWhatsNew() {
  if (whatsNewVersion.value) setLastSeenVersion(whatsNewVersion.value)
  whatsNewReleases.value = []
}

// Zurück-Taste bricht eine offene Rückfrage ab, statt die Einstellungen zu
// verlassen (E-59).
const removeConfirmGuard = installConfirmGuard(useRouter())

/**
 * Software-Abdunkelung als schwarzes Overlay.
 *
 * Die echte Displayhelligkeit setzt der native Teil (MainActivity.kt); dieses
 * Overlay wirkt zusätzlich und funktioniert auch dort, wo das Setzen der
 * Helligkeit vom Hersteller-ROM ignoriert wird (R-04). Seit E-22 trägt es die
 * Nachtschwärzung allein, wenn die App die Beleuchtung nicht regeln darf.
 *
 * Die Fallunterscheidung liegt in `lib/dim.ts` — dort ist sie testbar.
 */
const dimOpacity = computed(() => computeDim(store.display ?? null))

/**
 * Meldet die tatsächliche Ausrichtung ans Backend (E-26).
 *
 * Die Einstellung allein genügt nicht: bei „automatisch" bestimmt der
 * Lagesensor, und nur die WebView sieht das Ergebnis. Das Backend braucht es
 * für die Paarbildung (FA-08) — hochkant werden Querformate gepaart statt
 * Hochformate.
 */
const portraitQuery = window.matchMedia('(orientation: portrait)')

function reportOrientation() {
  void setFrameOrientation(portraitQuery.matches)
}

onMounted(async () => {
  // Laden, bis es gelingt (E-54, NF-02). Am Gerät kam `get_config` beim
  // Start mit „state not managed" zurück, weil Rust den Bildindex noch las —
  // und ohne Wiederholung blieb der Rahmen dunkel, bis jemand ihn neu
  // startete. Ein gescheiterter Versuch räumt seine Hörer weg, sonst käme
  // nach dem nächsten jedes Ereignis doppelt an.
  await retryUntilResolved(
    async () => {
      store.dispose()
      await store.load()
    },
    {
      onError: (e, attempt) =>
        console.error(`Konfiguration nicht geladen (Versuch ${attempt}), es folgt ein weiterer`, e),
    },
  )
  loaded.value = true
  // Erst die eingestellte Ausrichtung durchsetzen, dann melden, was dabei
  // herauskam — in der anderen Reihenfolge meldeten wir die alte Lage.
  await applyOrientation()
  reportOrientation()
  // Displaygröße einmalig melden, damit das Backend Fotos nicht größer
  // aufbereitet als der Schirm (NF-12, R-03).
  void reportDisplaySize()
  void appVersion()
    .then((version) => {
      const releases = checkWhatsNew(version)
      if (releases.length > 0) {
        whatsNewVersion.value = version
        whatsNewReleases.value = releases
      }
    })
    .catch(() => {})
  portraitQuery.addEventListener('change', reportOrientation)
  await keepAwake()
})

onBeforeUnmount(async () => {
  removeConfirmGuard()
  portraitQuery.removeEventListener('change', reportOrientation)
  store.dispose()
  await releaseAwake()
})
</script>

<template>
  <!-- Bis die Konfiguration steht, bleibt der Schirm dunkel, auch wenn das
       System hell eingestellt ist (E-64): ein Rahmen, der beim Einschalten
       weiß aufblitzt, leuchtet genau im falschen Moment ins Zimmer. -->
  <div class="app" :class="{ 'ss-always-dark': !loaded }">
    <RouterView v-if="loaded" />

    <SsConfirmHost />

    <WhatsNewModal
      v-if="whatsNewReleases.length > 0"
      :releases="whatsNewReleases"
      @close="closeWhatsNew"
    />

    <!-- Liegt über allem, fängt aber keine Berührungen ab: der Rahmen muss
         auch im abgedunkelten Zustand aufweckbar bleiben (FA-41, FA-55). -->
    <div
      v-if="dimOpacity > 0"
      class="dim"
      :style="{ opacity: dimOpacity }"
      aria-hidden="true"
    />
  </div>
</template>

<style scoped>
.app {
  position: relative;
  width: 100%;
  height: 100%;
  background: var(--ss-bg);
  overflow: hidden;
}

.dim {
  position: fixed;
  inset: 0;
  background: var(--ss-bg-night);
  pointer-events: none;
  z-index: 100;
  transition: opacity 1.2s ease;
}
</style>
