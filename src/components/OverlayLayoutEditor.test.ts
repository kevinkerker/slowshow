import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import de from '@/locales/de.json'
import OverlayLayoutEditor from './OverlayLayoutEditor.vue'

function mountEditor(props = {}) {
  const i18n = createI18n({ legacy: false, locale: 'de', messages: { de } })
  return mount(OverlayLayoutEditor, {
    props: {
      clockZone: 'bottomLeft',
      captionZone: 'bottomRight',
      clockScale: 'medium',
      captionScale: 'medium',
      ...props,
    },
    global: { plugins: [i18n] },
  })
}

describe('OverlayLayoutEditor (E-90)', () => {
  it('verschiebt einen Block per Tipp in eine freie Zone', async () => {
    const w = mountEditor()
    const clock = w.get('[data-block="clock"]')
    await clock.trigger('pointerdown', { button: 0, pointerId: 1, clientX: 10, clientY: 10 })
    await clock.trigger('pointerup', { button: 0, pointerId: 1, clientX: 10, clientY: 10 })

    await w.get('[data-zone="topLeft"]').trigger('click')
    expect(w.emitted('updateZones')).toEqual([['topLeft', 'bottomRight']])
  })

  it('tauscht beide Blöcke automatisch bei Kollision auf derselben Zone', async () => {
    const w = mountEditor()
    const clock = w.get('[data-block="clock"]')
    await clock.trigger('pointerdown', { button: 0, pointerId: 1, clientX: 10, clientY: 10 })
    await clock.trigger('pointerup', { button: 0, pointerId: 1, clientX: 10, clientY: 10 })

    await w.get('[data-zone="bottomRight"]').trigger('click')
    expect(w.emitted('updateZones')).toEqual([['bottomRight', 'bottomLeft']])
  })

  it('meldet Größenänderungen für Uhr und Bildinfos getrennt', async () => {
    const w = mountEditor()
    const buttons = w.findAll('.ss-segment')
    // 0..2 = clockScale (small, medium, large), 3..5 = captionScale
    await buttons[2].trigger('click')
    await buttons[3].trigger('click')
    expect(w.emitted('update:clockScale')).toEqual([['large']])
    expect(w.emitted('update:captionScale')).toEqual([['small']])
  })
})
