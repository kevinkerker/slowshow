/**
 * Ablauf der Diashow: Taktgeber, Vorausladen und Metadaten des aktuellen Bildes.
 *
 * Das Vorausladen (FA-31) gehört bewusst hierher und nicht ins Backend: nur die
 * WebView selbst kann ihren eigenen Bilddekoder vorwärmen. Das Backend liefert
 * lediglich die Liste der als Nächstes fälligen Ids und garantiert, dass deren
 * Dateien im Cache liegen und displaygerecht sind (NF-12).
 */

import { defineStore } from 'pinia'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { computed, ref } from 'vue'
import * as api from '@/lib/api'
import { EVENTS, slideIds, type CacheEntry, type LiveFrame, type Slide } from '@/lib/types'

export const useSlideshowStore = defineStore('slideshow', () => {
  const slide = ref<Slide | null>(null)
  const playing = ref(true)
  /** Metadaten der gerade sichtbaren Bilder — für die Einblendungen (FA-07). */
  const info = ref<Record<string, CacheEntry>>({})
  /** Anzahl Bilder in der Playlist; 0 heißt „noch keine Quelle eingerichtet". */
  const hasImages = ref(false)
  /**
   * Die Smart-Home-Ansicht liegt über der Diashow (FA-46).
   *
   * Getrennt von `playing`: die Diashow hält an, solange die Ansicht offen
   * ist, aber die Pause des Nutzers bleibt, wie sie war. Wer vorher pausiert
   * hatte, findet danach weiter ein pausiertes Bild vor; wer nicht, eine
   * laufende Diashow. Das Backend erfährt davon nichts — Home Assistant sieht
   * den Rahmen weiter als „läuft“ (E-47).
   */
  const suspended = ref(false)
  /**
   * Das aktuelle Foto ist per Pinch-to-Zoom vergrößert (E-84).
   *
   * Getrennt von `playing` und `suspended`: der Takt hält an, solange jemand
   * ins Bild zoomt, ohne den Pausenstatus oder den Smart-Home-Zustand zu
   * verändern.
   */
  const zoomSuspended = ref(false)

  let timer: ReturnType<typeof setTimeout> | null = null
  let unlisten: UnlistenFn[] = []

  /**
   * Taktparameter aus `start()`, damit auch `next()` und `prev()` den
   * Zeitgeber neu setzen können.
   *
   * Ohne das liefe nach einer Wischgeste der alte Zeitgeber weiter: wer eine
   * Sekunde vor dem regulären Wechsel weiterwischt, bekäme eine Sekunde später
   * gleich das übernächste Bild (FA-41 gegen FA-02).
   */
  let intervalGetter: () => number = () => 30
  let activeGetter: () => boolean = () => true

  /**
   * Vorgeladene Bilder festhalten.
   *
   * Ohne diese Referenzen dürfte die WebView die dekodierten Bilder sofort
   * wieder verwerfen — dann wäre das Vorausladen wirkungslos. Die Zahl ist
   * durch `prefetchCount` begrenzt (NF-03, R-03).
   */
  const preloaded = new Map<string, HTMLImageElement>()

  const currentIds = computed(() => slideIds(slide.value))

  /** Zuletzt gemeldetes Einzelbild eines Kamerastroms (E-67). */
  const lastLiveFrame = ref<LiveFrame | null>(null)
  /**
   * Das Einzelbild, das die Bühne zeigen soll — nur solange sein Strom an der
   * Wand hängt. Ein verspätetes Ereignis eines beendeten Stroms fällt so von
   * selbst heraus; Fremdbild-Ids werden nie wiederverwendet.
   */
  const liveFrame = computed(() => {
    const live = lastLiveFrame.value
    return live && currentIds.value.includes(live.id) ? live : null
  })

  async function start(intervalSeconds: () => number, active: () => boolean) {
    intervalGetter = intervalSeconds
    activeGetter = active

    slide.value = await api.currentSlide()
    playing.value = await api.isPlaying()
    await refreshInfo()

    unlisten.push(
      await listen<Slide | null>(EVENTS.slide, async (e) => {
        slide.value = e.payload
        // Vor dem Nachladen der Metadaten: die Anzeigedauer läuft ab dem
        // Bildwechsel, und ein Fehler beim Nachladen darf den Takt nicht
        // mitnehmen.
        restartTimer()
        await refreshInfo()
      }),
    )
    // Livebild (E-67): kein Bildwechsel, kein Takt, keine Metadaten — nur
    // die Nummer, unter der die Bühne das neueste Einzelbild nachlädt.
    unlisten.push(
      await listen<LiveFrame>(EVENTS.liveFrame, (e) => {
        lastLiveFrame.value = e.payload
      }),
    )
    // Smart-Home-Ansicht zu (FA-46): Timeout, Knopf oder Zurück-Taste. Die
    // Diashow läuft weiter, und zwar mit voller Anzeigedauer für das Bild,
    // das jetzt wieder zu sehen ist.
    unlisten.push(
      await listen(EVENTS.smartHomeClosed, () => resumeFromSmartHome()),
    )
    // Waehrend eines Syncs: sobald das erste Bild im Cache liegt, anzeigen,
    // statt bis zum Ende des Laufs zu warten.
    unlisten.push(
      await listen(EVENTS.syncProgress, async () => {
        if (slide.value) return
        slide.value = await api.currentSlide()
        if (slide.value) {
          await refreshInfo()
          await prefetch()
          restartTimer()
        }
      }),
    )
    // Nach einem Sync können neue Bilder dazugekommen sein (FA-28).
    unlisten.push(
      await listen(EVENTS.sync, async () => {
        if (!slide.value) {
          slide.value = await api.currentSlide()
          await refreshInfo()
          restartTimer()
        }
        await prefetch()
      }),
    )

    await prefetch()
    restartTimer()
  }

  function dispose() {
    if (timer) clearTimeout(timer)
    timer = null
    unlisten.forEach((fn) => fn())
    unlisten = []
    preloaded.clear()
  }

  /**
   * Setzt den Taktgeber neu.
   *
   * `setTimeout` statt `setInterval`: eine geänderte Anzeigedauer greift so
   * beim nächsten Wechsel, und es kann sich kein Rückstand aufstauen, wenn ein
   * Bildwechsel einmal länger dauert.
   */
  function restartTimer() {
    if (timer) clearTimeout(timer)
    timer = setTimeout(
      async () => {
        if (!playing.value || suspended.value || zoomSuspended.value || !activeGetter()) {
          // Pausiert, hinter der Smart-Home-Ansicht oder außerhalb der
          // Aktivzeit: weiter takten, aber nicht weiterschalten — sonst müsste
          // beim Fortsetzen erst ein voller Zyklus abgewartet werden.
          restartTimer()
          return
        }
        try {
          // Der Takt ist keine Geste: ein Fremdbild aus Home Assistant (E-52)
          // bleibt haengen, bis jemand weiterschaltet — das Backend gibt dem
          // Takt dann dasselbe Bild zurueck.
          await step(false)
        } catch (e) {
          // Ohne dieses Auffangen nimmt ein einzelner fehlgeschlagener Aufruf
          // den Taktgeber mit: `next` setzt ihn erst am Ende neu, und die
          // Diashow stünde ab da endgültig still. Auf einem Rahmen, der
          // wochenlang läuft, ist ein Fehlschlag kein Randfall (NF-02) —
          // aussehen würde es wie ein hängender Rahmen.
          console.error('Bildwechsel fehlgeschlagen', e)
          restartTimer()
        }
      },
      Math.max(1, intervalGetter()) * 1000,
    )
  }

  /** Weiterschalten; `manual` heisst Geste oder Knopf, sonst Taktgeber. */
  async function step(manual: boolean) {
    slide.value = await api.nextSlide(manual)
    await refreshInfo()
    // Nach einem Wechsel beginnt die volle Anzeigedauer neu.
    restartTimer()
    await prefetch()
  }

  /** Naechstes Bild von Hand (FA-41). Beendet ein Fremdbild (E-52). */
  async function next() {
    await step(true)
  }

  async function prev() {
    slide.value = await api.prevSlide(true)
    await refreshInfo()
    restartTimer()
    await prefetch()
  }

  /**
   * Öffnet die Smart-Home-Ansicht (FA-46, E-73).
   *
   * Liefert `false`, wenn das Backend sie nicht öffnet (keine Adresse, Nacht,
   * Desktop) oder die Brücke scheitert — der Aufrufer schaltet dann wie
   * bisher die Pause um. Ein Fehler wird nicht weitergereicht: ein Tipp auf
   * den Rahmen soll nie mit einer Fehlermeldung enden.
   */
  async function openSmartHome(label: string): Promise<boolean> {
    let opened = false
    try {
      opened = await api.openSmartHome(label)
    } catch (e) {
      console.error('Smart-Home-Ansicht nicht geöffnet', e)
    }
    if (opened) suspended.value = true
    return opened
  }

  /**
   * Zurück aus der Smart-Home-Ansicht: die Diashow läuft weiter.
   *
   * Auch gerufen, wenn eine Berührung die Diashow erreicht, obwohl die
   * Ansicht als offen gilt — dann liegt sie offenbar nicht mehr darüber, und
   * das Schließen-Ereignis ging verloren. Ohne das stünde der Rahmen still
   * (NF-01).
   */
  function resumeFromSmartHome() {
    if (!suspended.value) return
    suspended.value = false
    restartTimer()
  }

  /** Hält den Takt an, solange ein Foto gezoomt ist (E-84). */
  function setZoomSuspended(value: boolean) {
    if (zoomSuspended.value === value) return
    zoomSuspended.value = value
    if (!value) restartTimer()
  }

  async function togglePlaying() {
    playing.value = !playing.value
    await api.setPlaying(playing.value)
  }

  /** Aktuelles Bild aus der Diashow nehmen (FA-30). */
  async function excludeCurrent(): Promise<boolean> {
    const ids = currentIds.value
    if (ids.length === 0) return false
    await api.excludeImage(ids[0])
    return true
  }

  async function refreshInfo() {
    const ids = currentIds.value
    hasImages.value = ids.length > 0
    if (ids.length === 0) {
      info.value = {}
      return
    }
    const entries = await Promise.all(ids.map((id) => api.imageInfo(id)))
    const next: Record<string, CacheEntry> = {}
    entries.forEach((entry) => {
      if (entry) next[entry.id] = entry
    })
    info.value = next
  }

  /**
   * Lädt die nächsten Bilder und lässt sie dekodieren (FA-31).
   *
   * `decode()` ist der entscheidende Teil: ohne den Aufruf hätte die WebView
   * die Datei zwar geholt, würde sie aber erst beim Einblenden dekodieren —
   * und genau das erzeugt die sichtbare Ladepause, die NF-03 ausschließt.
   */
  async function prefetch() {
    let ids: string[]
    try {
      ids = await api.prefetchWindow()
    } catch {
      return
    }
    if (ids.length === 0) {
      preloaded.clear()
      return
    }

    // Was nicht mehr im Fenster liegt, darf die WebView vergessen.
    const wanted = new Set(ids)
    for (const id of [...preloaded.keys()]) {
      if (!wanted.has(id)) preloaded.delete(id)
    }

    await Promise.all(
      ids.map(async (id) => {
        if (preloaded.has(id)) return
        const img = new Image()
        img.src = api.imageUrl(id)
        try {
          await img.decode()
          preloaded.set(id, img)
        } catch {
          // Ein fehlendes Bild ist kein Grund anzuhalten — der Ringpuffer kann
          // es zwischenzeitlich verdrängt haben (FA-27).
        }
      }),
    )
  }

  return {
    slide,
    playing,
    info,
    hasImages,
    suspended,
    zoomSuspended,
    currentIds,
    liveFrame,
    start,
    dispose,
    next,
    prev,
    togglePlaying,
    openSmartHome,
    resumeFromSmartHome,
    setZoomSuspended,
    excludeCurrent,
    prefetch,
    restartTimer,
  }
})
