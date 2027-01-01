import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import {
  LAST_SEEN_VERSION_KEY,
  RELEASE_NOTES,
  checkWhatsNew,
  compareVersions,
  getCurrentReleaseNotes,
  getLastSeenVersion,
  getReleasesSince,
  parseVersion,
  setLastSeenVersion,
} from './whatsNew'
import WhatsNewModal from '@/components/WhatsNewModal.vue'
import { i18n } from './i18n'
import de from '@/locales/de.json'
import en from '@/locales/en.json'

function createMemoryStorage(initial: Record<string, string> = {}) {
  const map = new Map(Object.entries(initial))
  return {
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => {
      map.set(key, value)
    },
  }
}

function resolveKey(tree: Record<string, unknown>, path: string): unknown {
  return path.split('.').reduce<unknown>((acc, part) => {
    if (acc && typeof acc === 'object' && part in acc) {
      return (acc as Record<string, unknown>)[part]
    }
    return undefined
  }, tree)
}

describe('parseVersion & compareVersions', () => {
  it('parst SemVer mit und ohne Patch oder v-Präfix', () => {
    expect(parseVersion('1.7.0')).toEqual([1, 7, 0])
    expect(parseVersion('1.7')).toEqual([1, 7, 0])
    expect(parseVersion('v1.5.1-rc.1')).toEqual([1, 5, 1])
    expect(parseVersion('')).toBeNull()
    expect(parseVersion('abc')).toBeNull()
    expect(parseVersion('1')).toBeNull()
  })

  it('vergleicht Versionen numerisch statt lexikografisch', () => {
    expect(compareVersions('1.4.0', '1.7.0')).toBeLessThan(0)
    expect(compareVersions('1.10.0', '1.7.0')).toBeGreaterThan(0)
    expect(compareVersions('1.7', '1.7.0')).toBe(0)
    expect(compareVersions('1.5.1', '1.5.0')).toBeGreaterThan(0)
    expect(compareVersions('2.0.0', '1.9.9')).toBeGreaterThan(0)
  })
})

describe('checkWhatsNew', () => {
  it('zeigt bei Erstinstallation kein Popup und merkt still die Version', () => {
    const storage = createMemoryStorage()
    const releases = checkWhatsNew('1.7.0', storage)

    expect(releases).toEqual([])
    expect(getLastSeenVersion(storage)).toBe('1.7.0')
  })

  it('zeigt bei gleicher Version kein Popup', () => {
    const storage = createMemoryStorage({ [LAST_SEEN_VERSION_KEY]: '1.7.0' })
    expect(checkWhatsNew('1.7.0', storage)).toEqual([])
  })

  it('zeigt bei Downgrade kein Popup', () => {
    const storage = createMemoryStorage({ [LAST_SEEN_VERSION_KEY]: '1.7.0' })
    expect(checkWhatsNew('1.6.0', storage)).toEqual([])
  })

  it('zeigt bei Minor-Update die neuen Einträge und aktualisiert den Speicher noch nicht', () => {
    const storage = createMemoryStorage({ [LAST_SEEN_VERSION_KEY]: '1.6.0' })
    const releases = checkWhatsNew('1.7.0', storage)

    expect(releases.map((r) => r.version)).toEqual(['1.7'])
    // Erst beim Schließen des Modals wird lastSeenVersion aktualisiert.
    expect(getLastSeenVersion(storage)).toBe('1.6.0')

    setLastSeenVersion('1.7.0', storage)
    expect(checkWhatsNew('1.7.0', storage)).toEqual([])
  })

  it('sammelt bei übersprungenen Versionen alle dazwischenliegenden Einträge', () => {
    const storage = createMemoryStorage({ [LAST_SEEN_VERSION_KEY]: '1.4.2' })
    const releases = checkWhatsNew('1.7.0', storage)

    expect(releases.map((r) => r.version)).toEqual(['1.7', '1.6', '1.5'])
  })

  it('zeigt bei reinem Patch-Update ohne eigene Einträge kein leeres Popup und merkt die Version', () => {
    const storage = createMemoryStorage({ [LAST_SEEN_VERSION_KEY]: '1.7.0' })
    const releases = checkWhatsNew('1.7.1', storage)

    expect(releases).toEqual([])
    expect(getLastSeenVersion(storage)).toBe('1.7.1')
  })

  it('ignoriert ungültige oder leere Versionsnummern', () => {
    const storage = createMemoryStorage()
    expect(checkWhatsNew('', storage)).toEqual([])
    expect(getLastSeenVersion(storage)).toBeNull()
  })
})

describe('getReleasesSince & getCurrentReleaseNotes', () => {
  it('liefert ab älterer Version alle Release-Notes bis zur aktuellen Version', () => {
    expect(getReleasesSince('1.3.0', '1.7.0').map((r) => r.version)).toEqual([
      '1.7',
      '1.6',
      '1.5',
      '1.4',
    ])
  })

  it('liefert für den manuellen Aufruf die aktuelle Version', () => {
    expect(getCurrentReleaseNotes('1.10.3').map((r) => r.version)).toEqual(['1.10'])
    expect(getCurrentReleaseNotes('1.9.0').map((r) => r.version)).toEqual(['1.9'])
    expect(getCurrentReleaseNotes('1.8.0').map((r) => r.version)).toEqual(['1.8'])
    expect(getCurrentReleaseNotes('1.5.1').map((r) => r.version)).toEqual(['1.5'])
    expect(getCurrentReleaseNotes('1.11.0').map((r) => r.version)).toEqual(['1.10'])
  })

  it('verweist in allen Einträgen auf vorhandene i18n-Schlüssel in DE und EN', () => {
    expect(RELEASE_NOTES.map((r) => r.version)).toEqual([
      '1.10',
      '1.9',
      '1.8',
      '1.7',
      '1.6',
      '1.5',
      '1.4',
    ])
    for (const release of RELEASE_NOTES) {
      expect(release.items.length).toBeGreaterThan(0)
      for (const item of release.items) {
        expect(typeof resolveKey(de, item.titleKey), `DE ${item.titleKey}`).toBe('string')
        expect(typeof resolveKey(de, item.bodyKey), `DE ${item.bodyKey}`).toBe('string')
        expect(typeof resolveKey(en, item.titleKey), `EN ${item.titleKey}`).toBe('string')
        expect(typeof resolveKey(en, item.bodyKey), `EN ${item.bodyKey}`).toBe('string')
      }
    }
  })
})

describe('WhatsNewModal', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    i18n.global.locale.value = 'de'
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('schließt automatisch nach 60 s ohne Interaktion (Bilderrahmen-sicher)', () => {
    const wrapper = mount(WhatsNewModal, {
      props: { releases: getCurrentReleaseNotes('1.7.0') },
      global: { plugins: [i18n] },
    })

    vi.advanceTimersByTime(59_999)
    expect(wrapper.emitted('close')).toBeUndefined()

    vi.advanceTimersByTime(1)
    expect(wrapper.emitted('close')).toHaveLength(1)
    wrapper.unmount()
  })

  it('schließt auf Escape, Backdrop-Klick und Schließen-Knopf', async () => {
    const w1 = mount(WhatsNewModal, {
      props: { releases: getCurrentReleaseNotes('1.7.0') },
      global: { plugins: [i18n] },
    })
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    expect(w1.emitted('close')).toHaveLength(1)
    w1.unmount()

    const w2 = mount(WhatsNewModal, {
      props: { releases: getCurrentReleaseNotes('1.7.0') },
      global: { plugins: [i18n] },
    })
    await w2.get('.backdrop').trigger('click')
    expect(w2.emitted('close')).toHaveLength(1)
    w2.unmount()

    const w3 = mount(WhatsNewModal, {
      props: { releases: getCurrentReleaseNotes('1.7.0') },
      global: { plugins: [i18n] },
    })
    await w3.get('button').trigger('click')
    expect(w3.emitted('close')).toHaveLength(1)
    w3.unmount()
  })
})
