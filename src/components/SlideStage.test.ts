import { describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import SlideStage from './SlideStage.vue'
import { imageUrl } from '@/lib/api'
import type { Slide } from '@/lib/types'

/**
 * Livebild eines Kamerastroms auf der Bühne (E-67).
 *
 * Ein neues Einzelbild darf nur die Quelle des Bildes tauschen. Legte es eine
 * neue Ebene an, blendete die Bühne fünfmal je Sekunde über — auf einem alten
 * Tablet ein Dauerflimmern, und jedes Mal liefe die Überblendung von vorn.
 */

const LIVE = { kind: 'single', id: 'x_1' } as Slide

function buehne() {
  return mount(SlideStage, {
    props: {
      slide: LIVE,
      fitMode: 'contain',
      transitionEnabled: true,
      transitionMs: 800,
      kenBurns: false,
      liveFrame: null,
    },
  })
}

describe('SlideStage — Livebild (E-67)', () => {
  it('laedt das neue Einzelbild in dasselbe Bildelement', async () => {
    const w = buehne()
    await w.vm.$nextTick()
    const vorher = w.get('.layer.visible img').element

    await w.setProps({ liveFrame: { id: 'x_1', frame: 3 } })
    const img = w.get('.layer.visible img')
    expect(img.element, 'neues Bildelement heisst neue Ebene').toBe(vorher)
    expect(img.attributes('src')).toBe(`${imageUrl('x_1')}?f=3`)
    expect(w.findAll('.layer.visible')).toHaveLength(1)
  })

  it('zeigt Fotos der Sammlung unveraendert', async () => {
    // Auch wenn noch ein Einzelbild eines beendeten Stroms im Umlauf ist.
    const w = buehne()
    await w.setProps({
      slide: { kind: 'single', id: 'ea9c' } as Slide,
      liveFrame: { id: 'x_1', frame: 3 },
    })
    const srcs = w.findAll('img').map((i) => i.attributes('src'))
    expect(srcs).toContain(imageUrl('ea9c'))
    expect(srcs).not.toContain(`${imageUrl('ea9c')}?f=3`)
  })

  it('rendert Videos im <video>-Element stumm und meldet Ende (E-88)', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'vid1' } as Slide,
        fitMode: 'contain',
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: true,
        isVideo: true,
        playing: true,
        muted: true,
      },
    })
    await w.vm.$nextTick()
    const video = w.get('.layer.visible video')
    expect(video.attributes('src')).toBe(imageUrl('vid1'))
    expect((video.element as HTMLVideoElement).muted).toBe(true)

    await video.trigger('ended')
    expect(w.emitted('videoEnded')).toHaveLength(1)
  })

  it('setzt object-position und transform-origin aus focalPoints (E-92)', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'f1' } as Slide,
        fitMode: 'cover',
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: true,
        focalPoints: { f1: { x: 0.25, y: 0.35 } },
      },
    })
    await w.vm.$nextTick()
    const img = w.get('.layer.visible img').element as HTMLImageElement
    expect(img.style.objectPosition).toBe('25% 35%')
    expect(img.style.transformOrigin).toBe('25% 35%')
  })

  it('zeigt weichgezeichneten Hintergrund bei starkem Beschnittverlust (E-93)', async () => {
    Object.defineProperty(window, 'innerWidth', { value: 1920, configurable: true })
    Object.defineProperty(window, 'innerHeight', { value: 1080, configurable: true })

    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'p1' } as Slide,
        fitMode: 'cover',
        portraitMode: 'blur',
        dimensions: { p1: { width: 1000, height: 1800 } },
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: false,
      },
    })
    await w.vm.$nextTick()

    expect(w.find('.layer.visible .photo-backdrop').exists()).toBe(true)
    const fg = w.get('.layer.visible img.photo')
    expect(fg.classes()).toContain('contain')
    expect(fg.classes()).toContain('over-backdrop')

    // Bei portraitMode 'fill' wird kein Backdrop gerendert, sondern hart gefüllt.
    await w.setProps({ portraitMode: 'fill' })
    expect(w.find('.layer.visible .photo-backdrop').exists()).toBe(false)
    expect(w.get('.layer.visible img.photo').classes()).toContain('cover')

    // Normales 4:3-Foto (cropLoss <= 0.35) bleibt randlos mit cover.
    await w.setProps({
      portraitMode: 'blur',
      dimensions: { p1: { width: 1600, height: 1200 } },
    })
    expect(w.find('.layer.visible .photo-backdrop').exists()).toBe(false)
    expect(w.get('.layer.visible img.photo').classes()).toContain('cover')
  })

  it('haengt Cache-Busting-Revision nach Drehung an (E-94)', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'r1' } as Slide,
        fitMode: 'contain',
        revisions: { r1: 1090 },
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: false,
      },
    })
    await w.vm.$nextTick()
    expect(w.get('.layer.visible img.photo').attributes('src')).toBe(`${imageUrl('r1')}?r=1090`)
  })

  it('meldet Videozeit und startet per replayVideo von vorn (E-96)', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'vid2' } as Slide,
        fitMode: 'contain',
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: false,
        isVideo: true,
        playing: true,
        muted: true,
      },
    })
    await w.vm.$nextTick()
    const videoEl = w.get('.layer.visible video').element as HTMLVideoElement
    Object.defineProperty(videoEl, 'duration', { value: 34, configurable: true })
    videoEl.currentTime = 12
    const playSpy = vi.spyOn(videoEl, 'play').mockResolvedValue(undefined)

    await w.get('.layer.visible video').trigger('timeupdate')
    expect(w.emitted('videoTime')?.[0]).toEqual([12, 34])

    ;(w.vm as unknown as { replayVideo: () => void }).replayVideo()
    expect(videoEl.currentTime).toBe(0)
    expect(playSpy).toHaveBeenCalled()
    const events = w.emitted('videoTime') ?? []
    expect(events[events.length - 1]).toEqual([0, 34])
  })

  it('startet ein beendetes Video beim Wechsel nicht erneut (Hold Last Frame)', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'vid3' } as Slide,
        fitMode: 'contain',
        transitionEnabled: true,
        transitionMs: 800,
        kenBurns: false,
        isVideo: true,
        playing: false,
        muted: true,
      },
    })
    await w.vm.$nextTick()
    const videoEl = w.get('.layer.visible video').element as HTMLVideoElement
    Object.defineProperty(videoEl, 'ended', { value: true, configurable: true })
    const playSpy = vi.spyOn(videoEl, 'play').mockResolvedValue(undefined)
    const pauseSpy = vi.spyOn(videoEl, 'pause').mockImplementation(() => {})

    // Reaktiver Toggle von playing oder erneutes canplay darf ein beendetes Video
    // nicht auf Frame 0 zurücksetzen.
    await w.setProps({ playing: true })
    await w.get('.layer.visible video').trigger('canplay')
    expect(playSpy).not.toHaveBeenCalled()
    expect(pauseSpy).toHaveBeenCalled()

    // Explizites replayVideo startet trotzdem wieder bei 0.
    ;(w.vm as unknown as { replayVideo: () => void }).replayVideo()
    expect(videoEl.currentTime).toBe(0)
    expect(playSpy).toHaveBeenCalledTimes(1)
  })

  it('startet Videos ohne Autoplay (playing=false) nicht automatisch (E-104)', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'vid4' } as Slide,
        fitMode: 'contain',
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: false,
        isVideo: true,
        playing: false,
        muted: true,
      },
    })
    await w.vm.$nextTick()
    const video = w.get('.layer.visible video')
    expect(video.attributes('autoplay')).toBeUndefined()
    const videoEl = video.element as HTMLVideoElement
    const playSpy = vi.spyOn(videoEl, 'play').mockResolvedValue(undefined)

    await video.trigger('canplay')
    expect(playSpy).not.toHaveBeenCalled()

    await w.setProps({ playing: true })
    expect(playSpy).toHaveBeenCalledTimes(1)
  })

  it('pausiert Ken Burns wenn playing false ist', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'kb1' } as Slide,
        fitMode: 'cover',
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: true,
        playing: false,
      },
    })
    await w.vm.$nextTick()
    const img = w.get('.layer.visible img.photo')
    expect(img.classes()).toContain('ken-burns')
    expect(img.classes()).toContain('ken-burns-paused')

    await w.setProps({ playing: true })
    expect(img.classes()).not.toContain('ken-burns-paused')
  })

  it('zeigt im uncropped-Zustand contain zentriert ohne Ken Burns (E-101)', async () => {
    const w = mount(SlideStage, {
      props: {
        slide: { kind: 'single', id: 'u1' } as Slide,
        fitMode: 'cover',
        transitionEnabled: false,
        transitionMs: 0,
        kenBurns: true,
        focalPoints: { u1: { x: 0.2, y: 0.8 } },
        stageTransform: { scale: 1, x: 0, y: 0, active: false, uncropped: true },
      },
    })
    await w.vm.$nextTick()
    const img = w.get('.layer.visible img.photo')
    expect(img.classes()).toContain('contain')
    expect(img.classes()).not.toContain('cover')
    expect(img.classes()).not.toContain('ken-burns')
    expect((img.element as HTMLImageElement).style.objectPosition).toBe('50% 50%')
  })
})
