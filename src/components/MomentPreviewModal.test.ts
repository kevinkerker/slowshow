import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import de from '@/locales/de.json'
import { imageUrl, thumbUrl, videoUrl } from '@/lib/api'
import type { CacheEntry } from '@/lib/types'
import MomentPreviewModal from './MomentPreviewModal.vue'

function makeEntry(overrides: Partial<CacheEntry> & { id: string }): CacheEntry {
  return {
    sourceId: 'src1',
    relPath: 'Urlaub/Nordsee 2025/IMG_001.jpg',
    fileName: 'IMG_001.jpg',
    mediaKind: 'image',
    etag: null,
    remoteSize: null,
    remoteMtime: null,
    takenAt: Math.floor(new Date(2025, 5, 14, 15, 30).getTime() / 1000),
    latitude: null,
    longitude: null,
    locationCity: null,
    locationCountry: null,
    width: 1920,
    height: 1080,
    rotationDeg: 0,
    bytes: 123456,
    addedAt: 1700000000,
    lastShown: null,
    showCount: 0,
    excluded: false,
    thumbBytes: 4000,
    mail: null,
    ...overrides,
  }
}

const PHOTOS: CacheEntry[] = [
  makeEntry({
    id: 'p1',
    fileName: 'Strand.jpg',
    relPath: 'Urlaub/Nordsee 2025/Strand.jpg',
    locationCity: 'Sylt',
    locationCountry: 'DE',
    latitude: 54.9079,
    longitude: 8.3093,
  }),
  makeEntry({
    id: 'p2',
    fileName: 'Wellen.jpg',
    relPath: 'Wellen.jpg',
    locationCity: 'Paris',
    locationCountry: 'FR',
    latitude: null,
    longitude: null,
  }),
  makeEntry({
    id: 'v3',
    fileName: 'Clip.mp4',
    relPath: 'Urlaub/Videos/Clip.mp4',
    mediaKind: 'video',
  }),
]

function mountModal(props: Partial<InstanceType<typeof MomentPreviewModal>['$props']> = {}) {
  const i18n = createI18n({ legacy: false, locale: 'de', messages: { de } })
  return mount(MomentPreviewModal, {
    props: {
      photos: PHOTOS,
      initialIndex: 0,
      sourceNames: { src1: 'NAS Fotos' },
      revisions: {},
      language: 'de',
      ...props,
    },
    global: { plugins: [i18n] },
  })
}

describe('MomentPreviewModal (E-95)', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('zeigt Positionszähler, Metadaten, Cache-Busting-URL und Rand-Stopp per Pfeile', async () => {
    const w = mountModal({ revisions: { p1: 1090 } })

    expect(w.get('[data-test="counter"]').text()).toBe('1 / 3')
    expect(w.get('img.preview-media').attributes('src')).toBe(imageUrl('p1', 1090))
    expect(w.get('.info-title').text()).toBe('Strand')
    expect(w.get('[data-test="meta-folder"]').text()).toBe('Nordsee 2025')
    expect(w.get('[data-test="location-btn"]').text()).toBe('Sylt')

    const prev = w.get('[data-test="prev"]')
    const next = w.get('[data-test="next"]')
    expect(prev.attributes('disabled')).toBeDefined()
    expect(next.attributes('disabled')).toBeUndefined()

    // Vorwärts blättern
    await next.trigger('click')
    expect(w.get('[data-test="counter"]').text()).toBe('2 / 3')
    expect(w.get('.info-title').text()).toBe('Wellen')
    // Direkt im Wurzelordner → Fallback auf Quellenname
    expect(w.get('[data-test="meta-folder"]').text()).toBe('NAS Fotos')
    // Ohne Koordinaten kein klickbarer Karten-Button
    expect(w.find('[data-test="location-btn"]').exists()).toBe(false)
    expect(w.get('[data-test="location-text"]').text()).toContain('Paris')

    // Weiter zum letzten Bild (Video)
    await next.trigger('click')
    expect(w.get('[data-test="counter"]').text()).toBe('3 / 3')
    expect(w.get('video.preview-media').attributes('src')).toBe(videoUrl('v3'))
    expect(w.find('[data-test="rotate"]').exists()).toBe(false)
    expect(next.attributes('disabled')).toBeDefined()

    // Rand-Stopp: nochmaliges Klicken bleibt beim letzten Bild
    await next.trigger('click')
    expect(w.get('[data-test="counter"]').text()).toBe('3 / 3')

    // Zurück blättern
    await prev.trigger('click')
    expect(w.get('[data-test="counter"]').text()).toBe('2 / 3')

    w.unmount()
  })

  it('navigiert per 1-Finger-Wischen (Schwelle 40 px) und stoppt an den Rändern', async () => {
    const w = mountModal({ initialIndex: 0 })
    const box = w.get('.preview-lightbox')

    // Wisch nach rechts am ersten Bild → Rand-Stopp
    await box.trigger('pointerdown', { pointerId: 1, clientX: 100, clientY: 200 })
    await box.trigger('pointerup', { pointerId: 1, clientX: 180, clientY: 200 })
    expect(w.get('[data-test="counter"]').text()).toBe('1 / 3')

    // Zu kurzer Wisch (< 40 px) blättert nicht
    await box.trigger('pointerdown', { pointerId: 1, clientX: 200, clientY: 200 })
    await box.trigger('pointerup', { pointerId: 1, clientX: 170, clientY: 200 })
    expect(w.get('[data-test="counter"]').text()).toBe('1 / 3')

    // Wisch nach links (>= 40 px) → nächstes Bild
    await box.trigger('pointerdown', { pointerId: 1, clientX: 200, clientY: 200 })
    await box.trigger('pointerup', { pointerId: 1, clientX: 140, clientY: 205 })
    expect(w.get('[data-test="counter"]').text()).toBe('2 / 3')

    // Wisch nach rechts → zurück
    await box.trigger('pointerdown', { pointerId: 2, clientX: 100, clientY: 200 })
    await box.trigger('pointerup', { pointerId: 2, clientX: 160, clientY: 200 })
    expect(w.get('[data-test="counter"]').text()).toBe('1 / 3')

    w.unmount()
  })

  it('unterstützt Tastaturnavigation (ArrowLeft, ArrowRight, Escape)', async () => {
    const w = mountModal({ initialIndex: 1 })

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await w.vm.$nextTick()
    expect(w.get('[data-test="counter"]').text()).toBe('3 / 3')

    // Rand-Stopp per Tastatur
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await w.vm.$nextTick()
    expect(w.get('[data-test="counter"]').text()).toBe('3 / 3')

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft' }))
    await w.vm.$nextTick()
    expect(w.get('[data-test="counter"]').text()).toBe('2 / 3')

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await w.vm.$nextTick()
    expect(w.emitted('close')).toHaveLength(1)

    w.unmount()
  })

  it('springt per Filmstreifen-Tipp direkt zum Bild und nutzt Cache-Busting auf Thumbnails', async () => {
    const w = mountModal({ initialIndex: 0, revisions: { p2: 2090 } })
    const thumbs = w.findAll('.film-thumb')
    expect(thumbs).toHaveLength(3)
    expect(thumbs[0].classes()).toContain('active')
    expect(thumbs[1].get('img').attributes('src')).toBe(thumbUrl('p2', 2090))

    await thumbs[2].trigger('click')
    expect(w.get('[data-test="counter"]').text()).toBe('3 / 3')
    expect(w.findAll('.film-thumb')[2].classes()).toContain('active')

    w.unmount()
  })

  it('schaltet Chrome (Info-Pane, Pfeile, Filmstreifen) per Tipp aufs Bild ein und aus', async () => {
    const w = mountModal()
    const box = w.get('.preview-lightbox')

    expect(w.find('[data-test="info-pane"]').exists()).toBe(true)
    expect(w.find('.filmstrip').exists()).toBe(true)
    expect(w.find('[data-test="prev"]').exists()).toBe(true)

    // Kurzer Tipp ohne Wischen → Chrome aus
    await box.trigger('pointerdown', { pointerId: 1, clientX: 300, clientY: 300 })
    await box.trigger('pointerup', { pointerId: 1, clientX: 302, clientY: 301 })
    expect(w.find('[data-test="info-pane"]').exists()).toBe(false)
    expect(w.find('.filmstrip').exists()).toBe(false)
    expect(w.find('[data-test="prev"]').exists()).toBe(false)

    // Erneuter Tipp → Chrome wieder ein
    await box.trigger('pointerdown', { pointerId: 1, clientX: 300, clientY: 300 })
    await box.trigger('pointerup', { pointerId: 1, clientX: 300, clientY: 300 })
    expect(w.find('[data-test="info-pane"]').exists()).toBe(true)
    expect(w.find('.filmstrip').exists()).toBe(true)

    w.unmount()
  })

  it('emittiert openMap, rotate und exclude mit dem aktuellen Eintrag', async () => {
    const w = mountModal({ initialIndex: 0 })

    await w.get('[data-test="location-btn"]').trigger('click')
    expect(w.emitted('openMap')).toEqual([[PHOTOS[0]]])

    await w.get('[data-test="rotate"]').trigger('click')
    expect(w.emitted('rotate')).toEqual([[PHOTOS[0]]])

    await w.get('[data-test="exclude"]').trigger('click')
    expect(w.emitted('exclude')).toEqual([[PHOTOS[0]]])

    w.unmount()
  })

  it('klemmt den Index sauber beim Entfernen des letzten Fotos und schließt bei leerer Liste', async () => {
    const w = mountModal({ initialIndex: 2 })
    expect(w.get('[data-test="counter"]').text()).toBe('3 / 3')

    await w.setProps({ photos: PHOTOS.slice(0, 2) })
    expect(w.get('[data-test="counter"]').text()).toBe('2 / 2')
    expect(w.get('.info-title').text()).toBe('Wellen')

    await w.setProps({ photos: [] })
    expect(w.emitted('close')).toHaveLength(1)

    w.unmount()
  })

  it('schließt nach 60 s ohne Interaktion automatisch und setzt Timer bei Aktivität zurück', async () => {
    const w = mountModal()

    vi.advanceTimersByTime(50_000)
    expect(w.emitted('close')).toBeUndefined()

    // Interaktion (Pfeil-Taste) setzt Timer zurück
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }))
    await w.vm.$nextTick()

    vi.advanceTimersByTime(50_000)
    expect(w.emitted('close')).toBeUndefined()

    // Filmstreifen-Scroll setzt Timer ebenfalls zurück
    await w.get('.filmstrip').trigger('scroll')
    vi.advanceTimersByTime(50_000)
    expect(w.emitted('close')).toBeUndefined()

    // Weitere 10 s ohne Aktivität → schließt bei 60 s
    vi.advanceTimersByTime(10_000)
    expect(w.emitted('close')).toHaveLength(1)

    w.unmount()
  })
})
