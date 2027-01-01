import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { mount } from '@vue/test-utils'
import SystemPane from './SystemPane.vue'
import { CANCEL, confirmRequest, settle } from '@/composables/useConfirm'
import { i18n } from '@/lib/i18n'
import * as api from '@/lib/api'
import * as saf from '@/lib/saf'
import { useConfigStore } from '@/stores/config'
import type { AppConfig } from '@/lib/types'

/**
 * Sicherung exportieren und einspielen (FA-45).
 *
 * Geprueft wird die Weiche, nicht der Systemdialog: auf Android geht beides
 * ueber eine Datei, auf dem Schreibtisch ueber die Zwischenablage. Der Grund
 * fuer die Weiche steckt in einem Fehler, der lange unbemerkt blieb — der
 * Export ueber `navigator.clipboard` gelang, der Import scheiterte immer an
 * "Read permission denied", weil Androids WebView `clipboard-read` nicht
 * gewaehren kann. Eine Sicherung, die man nie zurueckspielen kann, meldet
 * trotzdem Erfolg. Deshalb liegt hier der Test.
 */

beforeAll(() => {
  i18n.global.locale.value = 'de'
})

afterEach(() => settle(CANCEL))

const CONFIG = {
  language: 'de',
  cache: { maxBytes: 2_000_000_000, quality: 'standard' },
  remote: { enabled: false, port: 8090 },
  upnp: { enabled: false, port: 8128, udn: 'uuid:test', friendlyName: 'Slowshow' },
  mqtt: { enabled: false, host: '', port: 1883, username: '', baseTopic: 'slowshow' },
  sources: [],
} as unknown as AppConfig

function setup(config: AppConfig = CONFIG) {
  setActivePinia(createPinia())
  const store = useConfigStore()
  store.config = config
  return mount(SystemPane, { global: { plugins: [i18n] } })
}

beforeEach(() => {
  vi.restoreAllMocks()
  vi.spyOn(api, 'storageBreakdown').mockResolvedValue({ byYear: [], bySender: [] })
  vi.spyOn(api, 'cacheStorageStatus').mockResolvedValue({
    currentVolumeId: 'device',
    missingSd: false,
    moving: false,
    cacheBytes: 512 * 1024 * 1024,
    volumes: [
      {
        id: 'device',
        path: '/data/files',
        removable: false,
        ready: true,
        label: 'Internal',
        freeBytes: 10 * 1024 * 1024 * 1024,
        totalBytes: 32 * 1024 * 1024 * 1024,
      },
    ],
  })
  vi.spyOn(api, 'hasMqttPassword').mockResolvedValue(false)
  vi.spyOn(api, 'mqttStatus').mockResolvedValue({ connected: false, lastError: null } as never)
  vi.spyOn(api, 'appVersion').mockResolvedValue('1.0.0')
})

/**
 * Die angezeigte Fassung.
 *
 * Hier stand eine feste Zeichenkette `0.1.0`, waehrend `package.json`,
 * `Cargo.toml` und `tauri.conf.json` laengst auf 1.0.0 standen. Wer eine
 * Fehlermeldung schickt, liest die Zahl aus dieser Zeile ab — eine falsche
 * schickt die Fehlersuche in die Irre, und auffallen kann es niemandem, weil
 * nichts sie mit dem Bau verbindet.
 */
describe('Fassung', () => {
  it('zeigt die Fassung des laufenden Baus', async () => {
    vi.spyOn(api, 'appVersion').mockResolvedValue('2.3.4')

    const w = setup()
    await vi.waitFor(() => expect(w.text()).toContain('Version 2.3.4'))
  })

  it('schreibt keine Fassung hin, solange keine bekannt ist', async () => {
    // Lieber gar nichts als eine Platzhalterzahl: eine angezeigte Version, die
    // von nichts abhaengt, ist genau der Fehler von vorher.
    vi.spyOn(api, 'appVersion').mockRejectedValue(new Error('Brücke weg'))

    const w = setup()
    await vi.waitFor(() => expect(w.text()).not.toContain('Version'))
  })
})

/** Findet einen Knopf ueber seine Beschriftung. */
function button(wrapper: ReturnType<typeof setup>, label: string) {
  const found = wrapper.findAll('button').find((b) => b.text() === label)
  if (!found) throw new Error(`Knopf "${label}" nicht gefunden`)
  return found
}

describe('Sicherung auf Android', () => {
  beforeEach(() => {
    vi.spyOn(saf, 'isAvailable').mockResolvedValue(true)
  })

  it('schreibt den Export in eine Datei statt in die Zwischenablage', async () => {
    const save = vi.spyOn(saf, 'saveTextFile').mockResolvedValue('sicherung.json')
    vi.spyOn(api, 'exportConfig').mockResolvedValue('{"schemaVersion":1}')
    const clipboard = vi.fn()
    vi.stubGlobal('navigator', { clipboard: { writeText: clipboard } })

    const w = setup()
    await button(w, 'Exportieren').trigger('click')
    await vi.waitFor(() => expect(save).toHaveBeenCalled())

    expect(save.mock.calls[0][1]).toBe('{"schemaVersion":1}')
    expect(clipboard).not.toHaveBeenCalled()
  })

  it('nennt den geschriebenen Dateinamen', async () => {
    // Ohne Namen weiss niemand, wo die Sicherung gelandet ist -- der
    // Systemdialog laesst den Ordner frei waehlen.
    vi.spyOn(saf, 'saveTextFile').mockResolvedValue('slowshow-sicherung-2026-08-31.json')
    vi.spyOn(api, 'exportConfig').mockResolvedValue('{}')

    const w = setup()
    await button(w, 'Exportieren').trigger('click')
    await vi.waitFor(() => expect(w.text()).toContain('slowshow-sicherung-2026-08-31.json'))
  })

  it('liest den Import aus einer Datei', async () => {
    const importConfig = vi.spyOn(api, 'importConfig').mockResolvedValue(CONFIG)
    vi.spyOn(saf, 'openTextFile').mockResolvedValue({ content: '{"a":1}', name: 'x.json' })

    const w = setup()
    await button(w, 'Importieren').trigger('click')
    await vi.waitFor(() => expect(importConfig).toHaveBeenCalledWith('{"a":1}'))
  })

  it('meldet nichts, wenn der Dialog abgebrochen wird', async () => {
    // Abbrechen ist kein Fehler. Eine Meldung waere hier schlimmer als keine:
    // sie liest sich wie ein Scheitern, obwohl der Nutzer es so wollte.
    const importConfig = vi.spyOn(api, 'importConfig')
    vi.spyOn(saf, 'openTextFile').mockResolvedValue(null)

    const w = setup()
    await button(w, 'Importieren').trigger('click')
    await new Promise((r) => setTimeout(r, 0))

    expect(importConfig).not.toHaveBeenCalled()
    expect(w.find('.ss-feedback .text').exists()).toBe(false)
  })

  it('meldet einen fehlgeschlagenen Export als Export, nicht als Import', async () => {
    // Stand vorher falsch da: schlug der Export fehl, erschien "Import
    // fehlgeschlagen". Wer das liest, sucht an der falschen Stelle.
    vi.spyOn(api, 'exportConfig').mockRejectedValue(new Error('kein Platz'))

    const w = setup()
    await button(w, 'Exportieren').trigger('click')
    await vi.waitFor(() => expect(w.text()).toContain('Export fehlgeschlagen'))
    expect(w.text()).toContain('kein Platz')
    // Ein Fehler bleibt stehen und wird sofort vorgelesen (E-62).
    expect(w.get('.buttons .ss-feedback .error').attributes('role')).toBe('alert')
  })
})

/**
 * Rückmeldungen neben ihrem Auslöser (E-62).
 *
 * Vorher lief jede Meldung über eine Zeile ganz unten bei „Konfiguration" —
 * auch „Passwort gespeichert" zum MQTT-Feld, das weit darüber steht.
 */
describe('Rückmeldungen', () => {
  const MQTT_ON = {
    ...CONFIG,
    mqtt: { ...CONFIG.mqtt, enabled: true, discovery: false },
  } as unknown as AppConfig

  it('meldet das gespeicherte MQTT-Passwort beim Passwortfeld', async () => {
    vi.spyOn(api, 'setMqttPassword').mockResolvedValue()
    const w = setup(MQTT_ON)
    await w.get('input[type="password"]').setValue('geheim')
    await button(w, 'Speichern').trigger('click')

    await vi.waitFor(() => {
      const zeile = w.findAll('.row').find((r) => r.find('input[type="password"]').exists())
      expect(zeile?.text()).toContain('Passwort gespeichert')
    })
    // Und nicht mehr unten bei der Konfiguration.
    expect(w.get('.buttons').text()).not.toContain('Passwort gespeichert')
  })

  it('fragt vor dem Aufräumen der Datenbank im eigenen Dialog', async () => {
    vi.spyOn(api, 'checkDatabase').mockResolvedValue({
      missingFiles: ['a'],
      orphanFiles: ['b', 'c'],
      orphanThumbs: [],
      reclaimableBytes: 2048,
    } as never)
    const repair = vi.spyOn(api, 'repairDatabase').mockResolvedValue(2048)

    const w = setup()
    await button(w, 'Prüfen').trigger('click')
    await vi.waitFor(() => expect(w.text()).toContain('Aufräumen'))

    const aufraeumen = button(w, 'Aufräumen')
    // Destruktiv, also in der Gefahrenfarbe (E-58) — vorher nicht rot.
    expect(aufraeumen.classes()).toContain('ss-btn--danger')
    await aufraeumen.trigger('click')
    await vi.waitFor(() => expect(confirmRequest.value).toBeTruthy())

    expect(confirmRequest.value!.body).toContain('2 Datei(en)')
    expect(repair).not.toHaveBeenCalled()
    settle('confirm')
    await vi.waitFor(() => expect(repair).toHaveBeenCalled())
  })

  it('räumt nichts auf, wenn die Rückfrage abgebrochen wird', async () => {
    vi.spyOn(api, 'checkDatabase').mockResolvedValue({
      missingFiles: ['a'],
      orphanFiles: [],
      orphanThumbs: [],
      reclaimableBytes: 0,
    } as never)
    const repair = vi.spyOn(api, 'repairDatabase').mockResolvedValue(0)

    const w = setup()
    await button(w, 'Prüfen').trigger('click')
    await vi.waitFor(() => expect(w.text()).toContain('Aufräumen'))
    await button(w, 'Aufräumen').trigger('click')
    await vi.waitFor(() => expect(confirmRequest.value).toBeTruthy())
    settle(CANCEL)
    await new Promise((r) => setTimeout(r, 0))

    expect(repair).not.toHaveBeenCalled()
  })
})

describe('Sicherung auf dem Schreibtisch', () => {
  beforeEach(() => {
    vi.spyOn(saf, 'isAvailable').mockResolvedValue(false)
  })

  it('faellt auf die Zwischenablage zurueck', async () => {
    // Der Schreibtisch-Build ist Nebenprodukt (Lastenheft 1.3), aber dort
    // funktioniert die Zwischenablage vollstaendig -- lesen wie schreiben.
    const writeText = vi.fn(async () => {})
    vi.stubGlobal('navigator', { clipboard: { writeText } })
    vi.spyOn(api, 'exportConfig').mockResolvedValue('{"b":2}')

    const w = setup()
    await button(w, 'Exportieren').trigger('click')
    await vi.waitFor(() => expect(writeText).toHaveBeenCalledWith('{"b":2}'))
  })

  it('liest den Import aus der Zwischenablage', async () => {
    vi.stubGlobal('navigator', { clipboard: { readText: async () => '{"c":3}' } })
    const importConfig = vi.spyOn(api, 'importConfig').mockResolvedValue(CONFIG)

    const w = setup()
    await button(w, 'Importieren').trigger('click')
    await vi.waitFor(() => expect(importConfig).toHaveBeenCalledWith('{"c":3}'))
  })
})

/**
 * Abschnitt „Smart Home“ (FA-46).
 *
 * Was ohne Wirkung ist, steht nicht da: Rückkehrzeit und Ecke erst mit
 * Adresse, die Ecke nur mit Knopf.
 */
describe('Smart Home', () => {
  const ADRESSE = 'http://homeassistant.local:8123/wandtablet/jetzt?kiosk'

  function mitSmartHome(smartHome: Partial<AppConfig['smartHome']>) {
    return {
      ...CONFIG,
      smartHome: {
        url: '',
        timeoutSeconds: 120,
        showBackButton: true,
        backButtonCorner: 'topRight',
        ...smartHome,
      },
    } as AppConfig
  }

  function zeilen(w: ReturnType<typeof setup>) {
    return w.get('.smart-home').findAll('.label').map((l) => l.text())
  }

  it('zeigt ohne Adresse nur das Adressfeld', () => {
    const w = setup(mitSmartHome({}))
    expect(zeilen(w)).toEqual(['Adresse der Oberfläche'])
  })

  it('zeigt mit Adresse Rueckkehrzeit, Knopf und Ecke', () => {
    const w = setup(mitSmartHome({ url: ADRESSE }))
    expect(zeilen(w)).toEqual([
      'Adresse der Oberfläche',
      'Zurück zur Diashow nach',
      'Knopf „Diashow“ zeigen',
      'Ecke des Knopfs',
    ])
    // Voreinstellung zwei Minuten, Ecke oben rechts.
    const [zeit, ecke] = w.get('.smart-home').findAll('select')
    expect((zeit.element as HTMLSelectElement).selectedOptions[0].text.trim()).toBe('2 Minuten')
    expect((ecke.element as HTMLSelectElement).selectedOptions[0].text.trim()).toBe('Oben rechts')
  })

  it('blendet die Ecke aus, wenn der Knopf aus ist', () => {
    const w = setup(mitSmartHome({ url: ADRESSE, showBackButton: false }))
    expect(zeilen(w)).not.toContain('Ecke des Knopfs')
    expect(zeilen(w)).toContain('Knopf „Diashow“ zeigen')
  })

  it('meldet eine Adresse, die das Backend verworfen hat', async () => {
    // `smart_home::sanitize_url` leert alles ohne http(s). Ohne Rueckmeldung
    // saehe es aus, als haette das Feld die Eingabe vergessen.
    const leer = mitSmartHome({})
    vi.spyOn(api, 'setConfig').mockResolvedValue(leer)
    vi.spyOn(api, 'getDisplayState').mockResolvedValue({} as never)
    const w = setup(leer)

    const feld = w.get('.smart-home input')
    await feld.setValue('homeassistant.local:8123')
    await feld.trigger('change')
    await vi.waitFor(() => expect(w.text()).toContain('Nur Adressen mit http:// oder https://'))
  })

  it('reicht eine gueltige Adresse durch und schweigt', async () => {
    const gesetzt = mitSmartHome({ url: ADRESSE })
    const set = vi.spyOn(api, 'setConfig').mockResolvedValue(gesetzt)
    vi.spyOn(api, 'getDisplayState').mockResolvedValue({} as never)
    const w = setup(mitSmartHome({}))

    const feld = w.get('.smart-home input')
    await feld.setValue(ADRESSE)
    await feld.trigger('change')
    await vi.waitFor(() => expect(set).toHaveBeenCalled())
    expect(set.mock.calls[0][0].smartHome.url).toBe(ADRESSE)
    await vi.waitFor(() => expect(zeilen(w)).toContain('Zurück zur Diashow nach'))
    expect(w.text()).not.toContain('Nur Adressen mit')
  })
})

describe('System', () => {
  it('zeigt den entfernten Schalter „Einstellungen schützen“ nicht mehr (E-80)', () => {
    const w = setup()
    const labels = w.findAll('.row .label').map((l) => l.text())
    expect(labels).toContain('Sprache')
    expect(labels).not.toContain('Einstellungen schützen')
  })
})

describe('Cache-Schieberegler & Speicherort (E-99)', () => {
  const GIB = 1024 * 1024 * 1024

  it('zeigt den dynamischen Cache-Größen-Schieberegler samt Frei/Gesamt-Anzeige', async () => {
    const w = setup()
    await vi.waitFor(() => expect(w.text()).toContain('frei von'))
    const slider = w.get('input[aria-label="cache-size"]')
    expect(slider.attributes('min')).toBe('0.5')
    // 0.5 GB cache + 10 GB free - 0.5 GB reserve = 10 GB
    expect(slider.attributes('max')).toBe('10')
    expect(w.find('.storage-location').exists()).toBe(false)
  })

  it('zeigt den Speicherort-Bereich mit SD-Karte und fragt vor dem Wechsel nach', async () => {
    vi.spyOn(api, 'cacheStorageStatus').mockResolvedValue({
      currentVolumeId: 'device',
      missingSd: false,
      moving: false,
      cacheBytes: 1 * GIB,
      volumes: [
        {
          id: 'device',
          path: '/data/files',
          removable: false,
          ready: true,
          label: 'Internal',
          freeBytes: 8 * GIB,
          totalBytes: 32 * GIB,
        },
        {
          id: 'SD-1',
          path: '/storage/SD-1/files',
          removable: true,
          ready: true,
          label: 'SanDisk SD',
          freeBytes: 40 * GIB,
          totalBytes: 64 * GIB,
        },
      ],
    })
    const moveSpy = vi.spyOn(api, 'moveCacheStorage').mockResolvedValue({
      currentVolumeId: 'SD-1',
      missingSd: false,
      moving: false,
      cacheBytes: 1 * GIB,
      volumes: [
        {
          id: 'device',
          path: '/data/files',
          removable: false,
          ready: true,
          label: 'Internal',
          freeBytes: 9 * GIB,
          totalBytes: 32 * GIB,
        },
        {
          id: 'SD-1',
          path: '/storage/SD-1/files',
          removable: true,
          ready: true,
          label: 'SanDisk SD',
          freeBytes: 39 * GIB,
          totalBytes: 64 * GIB,
        },
      ],
    })
    vi.spyOn(api, 'cacheStats').mockResolvedValue({
      images: 10,
      bytes: 1 * GIB,
      maxBytes: 2 * GIB,
      excluded: 0,
      thumbBytes: 0,
    })
    vi.spyOn(api, 'sourceCounts').mockResolvedValue({})
    vi.spyOn(api, 'sourceVideoCounts').mockResolvedValue({})

    const w = setup()
    await vi.waitFor(() => expect(w.find('.storage-location').exists()).toBe(true))
    expect(w.text()).toContain('SanDisk SD')

    const sdCardBtn = w.findAll('.volume-card').find((b) => b.text().includes('SanDisk SD'))!
    await sdCardBtn.trigger('click')
    await vi.waitFor(() => expect(confirmRequest.value).toBeTruthy())
    expect(moveSpy).not.toHaveBeenCalled()

    settle('confirm')
    await vi.waitFor(() => expect(moveSpy).toHaveBeenCalledWith('SD-1'))
  })

  it('zeigt Warnbanner bei fehlender SD-Karte und erlaubt Wechsel auf Gerät', async () => {
    vi.spyOn(api, 'cacheStorageStatus').mockResolvedValue({
      currentVolumeId: 'SD-GONE',
      missingSd: true,
      moving: false,
      cacheBytes: 0,
      volumes: [
        {
          id: 'device',
          path: '/data/files',
          removable: false,
          ready: true,
          label: 'Internal',
          freeBytes: 12 * GIB,
          totalBytes: 32 * GIB,
        },
      ],
    })
    const switchSpy = vi.spyOn(api, 'switchMissingSdToDevice').mockResolvedValue({
      currentVolumeId: 'device',
      missingSd: false,
      moving: false,
      cacheBytes: 0,
      volumes: [
        {
          id: 'device',
          path: '/data/files',
          removable: false,
          ready: true,
          label: 'Internal',
          freeBytes: 12 * GIB,
          totalBytes: 32 * GIB,
        },
      ],
    })
    vi.spyOn(api, 'cacheStats').mockResolvedValue({
      images: 0,
      bytes: 0,
      maxBytes: 2 * GIB,
      excluded: 0,
      thumbBytes: 0,
    })
    vi.spyOn(api, 'sourceCounts').mockResolvedValue({})
    vi.spyOn(api, 'sourceVideoCounts').mockResolvedValue({})

    const w = setup()
    await vi.waitFor(() => expect(w.text()).toContain('SD-Karte nicht gefunden'))
    await button(w, 'Auf Gerät wechseln').trigger('click')
    await vi.waitFor(() => expect(switchSpy).toHaveBeenCalled())
  })
})
