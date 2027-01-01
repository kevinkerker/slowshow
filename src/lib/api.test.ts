import { afterEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { imageUrl, openSmartHome, reportDisplaySize, stageUrl, THUMB_PREFIX, thumbUrl } from './api'

/**
 * Die Bild-URLs sind eine Systemgrenze, die kein Compiler prüft: das Präfix
 * steht hier und noch einmal als `THUMB_PREFIX` in `src-tauri/src/lib.rs`.
 * Läuft es auseinander, liefert das Asset-Protokoll für jedes Vorschaubild
 * eine 404 — sichtbar erst als leeres Raster auf dem Gerät.
 */
describe('Bild-URLs', () => {
  it('nutzt fuer Vorschaubilder das vereinbarte Praefix', () => {
    expect(THUMB_PREFIX).toBe('t_')
  })

  it('haengt das Praefix vor die Id, nicht dahinter', () => {
    expect(thumbUrl('abc123')).toContain('t_abc123')
  })

  it('haelt Vollbild und Vorschau auseinander', () => {
    const id = 'ea9c9c9a37489830'
    expect(imageUrl(id)).not.toBe(thumbUrl(id))
    expect(imageUrl(id)).toContain(id)
  })

  it('laesst die Vollbild-URL unveraendert', () => {
    // Die Diashow laeuft ueber diese URL. Ein Praefix hier waere ein
    // Totalausfall der Anzeige, kein kosmetischer Fehler.
    const id = 'ea9c9c9a37489830'
    expect(imageUrl(id).endsWith(id)).toBe(true)
  })

  it('haengt optionale Cache-Busting-Revision an Bild- und Thumb-URLs an (E-94)', () => {
    expect(imageUrl('abc123', 0)).toBe(imageUrl('abc123'))
    expect(imageUrl('abc123', 90)).toBe(`${imageUrl('abc123')}?r=90`)
    expect(thumbUrl('abc123', 0)).toBe(thumbUrl('abc123'))
    expect(thumbUrl('abc123', 90)).toBe(`${thumbUrl('abc123')}?r=90`)
  })

  it('erzeugt eine Id, die als ein Pfadsegment durchgeht', () => {
    // Der Grund fuer das Praefix: `convertFileSrc` kodiert die Id als *ein*
    // Segment. Ein Schraegstrich darin wuerde zu %2F und liesse sich im
    // Backend nicht mehr am Pfad auftrennen.
    expect(THUMB_PREFIX).not.toContain('/')
    expect(encodeURIComponent(THUMB_PREFIX)).toBe(THUMB_PREFIX)
  })
})

/**
 * Livebild eines Kamerastroms (E-67): dieselbe Id, je Einzelbild eine neue URL.
 */
describe('stageUrl', () => {
  it('ist ohne Livebild die normale Bild-URL', () => {
    expect(stageUrl('ea9c', null)).toBe(imageUrl('ea9c'))
    expect(stageUrl('ea9c', undefined)).toBe(imageUrl('ea9c'))
  })

  it('haengt die Nummer des Einzelbilds als Anfrageparameter an', () => {
    // Im Pfad duerfte sie nicht stehen: das Asset-Protokoll sucht das Bild
    // unter dem Pfad, und `x_1` muss `x_1` bleiben.
    const url = stageUrl('x_1', { id: 'x_1', frame: 7 })
    expect(url).toBe(`${imageUrl('x_1')}?f=7`)
    expect(new URL(url).pathname.endsWith('/x_1')).toBe(true)
  })

  it('macht jedes Einzelbild zu einer neuen URL', () => {
    // Sonst laedt die WebView nichts nach, und das Livebild steht.
    expect(stageUrl('x_1', { id: 'x_1', frame: 1 })).not.toBe(
      stageUrl('x_1', { id: 'x_1', frame: 2 }),
    )
  })

  it('laesst andere Bilder in Ruhe', () => {
    // Im Paar-Modus steht ein Livebild nie; ein verspaetetes Ereignis darf
    // trotzdem kein fremdes Bild umbiegen.
    expect(stageUrl('ea9c', { id: 'x_1', frame: 3 })).toBe(imageUrl('ea9c'))
  })
})

/**
 * Die gemeldete Displaygröße deckelt im Backend die Zielgröße beim Aufbereiten
 * (NF-12). Wird sie zu klein gemeldet, werden Fotos unnötig weichgezeichnet;
 * zu groß gemeldet bleibt der Speicherfehler bestehen, an dem Android den
 * WebView-Renderer abgeschossen hat (R-03). `screen` liefert CSS-Pixel — die
 * Multiplikation mit `devicePixelRatio` ist der ganze Punkt der Funktion.
 */
describe('reportDisplaySize', () => {
  afterEach(() => vi.restoreAllMocks())

  function mitSchirm(w: number, h: number, ratio: number) {
    vi.spyOn(window.screen, 'width', 'get').mockReturnValue(w)
    vi.spyOn(window.screen, 'height', 'get').mockReturnValue(h)
    vi.spyOn(window, 'devicePixelRatio', 'get').mockReturnValue(ratio)
    return vi.mocked(invoke).mockResolvedValue(undefined)
  }

  it('rechnet CSS-Pixel in echte Pixel um', async () => {
    const aufruf = mitSchirm(960, 600, 2)
    await reportDisplaySize()
    expect(aufruf).toHaveBeenCalledWith('set_display_size', {
      width: 1920,
      height: 1200,
    })
  })

  it('kommt ohne devicePixelRatio aus', async () => {
    // In jsdom und auf manchen ROMs ist der Wert 0 oder undefiniert. Ohne den
    // Ersatz durch 1 meldete die App eine Displaygröße von null Pixeln — und
    // das Backend bereitete jedes Foto auf nichts herunter.
    const aufruf = mitSchirm(1920, 1200, 0)
    await reportDisplaySize()
    expect(aufruf).toHaveBeenCalledWith('set_display_size', {
      width: 1920,
      height: 1200,
    })
  })
})

describe('openSmartHome (FA-46)', () => {
  afterEach(() => vi.restoreAllMocks())

  it('ruft das Kommando mit der Aufschrift des Knopfs', async () => {
    // Der Name steht doppelt: hier und als `commands::open_smart_home`.
    vi.mocked(invoke).mockResolvedValue(true)
    expect(await openSmartHome('Diashow')).toBe(true)
    expect(invoke).toHaveBeenCalledWith('open_smart_home', { label: 'Diashow' })
  })
})
