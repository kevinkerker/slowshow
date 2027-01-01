import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  BRIGHTNESS_STEP_PERCENT,
  BRIGHTNESS_STEP_PX,
  BRIGHTNESS_THRESHOLD_PX,
  createGestureRecognizer,
  DRAG_MAX_OFFSET_PX,
  LONG_PRESS_MS,
  MOVE_TOLERANCE_PX,
  SWIPE_THRESHOLD_PX,
  tapZone,
  ZOOM_MAX,
} from './useGestures'

/** Breite der Bedienfläche in den Tests — Querformat eines Tablets. */
const WIDTH = 1280

function setup() {
  const calls = {
    onSwipeLeft: vi.fn(),
    onSwipeRight: vi.fn(),
    onTapLeft: vi.fn(),
    onTapCenter: vi.fn(),
    onTapRight: vi.fn(),
    onLongPress: vi.fn(),
  }
  return { calls, g: createGestureRecognizer(calls) }
}

/** Kurzer Tipp an Position `x`. */
function tap(g: ReturnType<typeof setup>['g'], x: number, y = 400) {
  g.down(x, y)
  g.up(x, y, WIDTH)
}

beforeEach(() => {
  vi.useFakeTimers()
})

describe('tapZone', () => {
  it('teilt die Fläche in Drittel', () => {
    expect(tapZone(0, 1200)).toBe('left')
    expect(tapZone(399, 1200)).toBe('left')
    expect(tapZone(600, 1200)).toBe('center')
    expect(tapZone(801, 1200)).toBe('right')
    expect(tapZone(1200, 1200)).toBe('right')
  })

  it('rechnet die Grenzen der Mitte zu', () => {
    // Genau auf der Kante soll nichts weitergeschaltet werden.
    expect(tapZone(400, 1200)).toBe('center')
    expect(tapZone(800, 1200)).toBe('center')
  })

  it('behandelt eine unbekannte Breite als Mitte', () => {
    // Sonst könnte ein Tipp bei fehlender Breite ungewollt weiterschalten.
    expect(tapZone(100, 0)).toBe('center')
    expect(tapZone(100, Number.NaN)).toBe('center')
    expect(tapZone(100, -5)).toBe('center')
  })
})

describe('Tippen (FA-41)', () => {
  it('rechts schaltet weiter', () => {
    const { calls, g } = setup()
    tap(g, WIDTH - 50)
    expect(calls.onTapRight).toHaveBeenCalledOnce()
    expect(calls.onTapCenter).not.toHaveBeenCalled()
  })

  it('links schaltet zurück', () => {
    const { calls, g } = setup()
    tap(g, 50)
    expect(calls.onTapLeft).toHaveBeenCalledOnce()
  })

  it('in der Mitte pausiert', () => {
    const { calls, g } = setup()
    tap(g, WIDTH / 2)
    expect(calls.onTapCenter).toHaveBeenCalledOnce()
    expect(calls.onTapLeft).not.toHaveBeenCalled()
    expect(calls.onTapRight).not.toHaveBeenCalled()
  })

  it('toleriert ein leichtes Verwackeln', () => {
    const { calls, g } = setup()
    g.down(WIDTH / 2, 400)
    g.up(WIDTH / 2 + MOVE_TOLERANCE_PX - 1, 402, WIDTH)
    expect(calls.onTapCenter).toHaveBeenCalledOnce()
  })

  it('zählt eine mittlere Strecke weder als Tippen noch als Wischen', () => {
    const { calls, g } = setup()
    g.down(WIDTH / 2, 400)
    g.up(WIDTH / 2 + 30, 400, WIDTH)
    expect(calls.onTapCenter).not.toHaveBeenCalled()
    expect(calls.onSwipeRight).not.toHaveBeenCalled()
  })

  it('wertet die Zone am Ort des Loslassens', () => {
    // Wer am Rand aufsetzt und minimal zur Mitte rutscht, meint die Zone,
    // in der der Finger abhebt.
    const { calls, g } = setup()
    g.down(WIDTH - 50, 400)
    g.up(WIDTH - 45, 400, WIDTH)
    expect(calls.onTapRight).toHaveBeenCalledOnce()
  })
})

describe('Wischen (FA-41)', () => {
  it('nach links schaltet weiter', () => {
    const { calls, g } = setup()
    g.down(700, 300)
    g.up(700 - SWIPE_THRESHOLD_PX - 10, 300, WIDTH)
    expect(calls.onSwipeLeft).toHaveBeenCalledOnce()
    expect(calls.onTapLeft).not.toHaveBeenCalled()
  })

  it('nach rechts schaltet zurück', () => {
    const { calls, g } = setup()
    g.down(300, 300)
    g.up(300 + SWIPE_THRESHOLD_PX + 10, 300, WIDTH)
    expect(calls.onSwipeRight).toHaveBeenCalledOnce()
  })

  it('geht dem Tippen vor', () => {
    // Ein Wisch endet fast immer in einer anderen Zone als er begann —
    // er darf nicht zusätzlich als Tipp gelten.
    const { calls, g } = setup()
    g.down(WIDTH - 100, 300)
    g.up(100, 300, WIDTH)
    expect(calls.onSwipeLeft).toHaveBeenCalledOnce()
    expect(calls.onTapLeft).not.toHaveBeenCalled()
    expect(calls.onTapCenter).not.toHaveBeenCalled()
  })

  it('ignoriert eine zu kurze Bewegung', () => {
    const { calls, g } = setup()
    g.down(700, 300)
    g.up(700 - SWIPE_THRESHOLD_PX + 5, 300, WIDTH)
    expect(calls.onSwipeLeft).not.toHaveBeenCalled()
  })

  it('wertet überwiegend senkrechtes Ziehen nicht als Wischen', () => {
    const { calls, g } = setup()
    g.down(700, 100)
    g.up(700 - SWIPE_THRESHOLD_PX - 10, 100 + 200, WIDTH)
    expect(calls.onSwipeLeft).not.toHaveBeenCalled()
    expect(calls.onTapCenter).not.toHaveBeenCalled()
  })
})

describe('Langer Druck (FA-43)', () => {
  it('öffnet nach der Haltezeit die Einstellungen', () => {
    const { calls, g } = setup()
    g.down(WIDTH / 2, 400)
    vi.advanceTimersByTime(LONG_PRESS_MS + 10)
    expect(calls.onLongPress).toHaveBeenCalledOnce()
  })

  it('funktioniert in jeder Zone', () => {
    for (const x of [50, WIDTH / 2, WIDTH - 50]) {
      const { calls, g } = setup()
      g.down(x, 400)
      vi.advanceTimersByTime(LONG_PRESS_MS + 10)
      expect(calls.onLongPress).toHaveBeenCalledOnce()
    }
  })

  it('löst danach kein Tippen aus', () => {
    // Sonst würde das Öffnen der Einstellungen zusätzlich weiterschalten.
    const { calls, g } = setup()
    g.down(WIDTH - 50, 400)
    vi.advanceTimersByTime(LONG_PRESS_MS + 10)
    g.up(WIDTH - 50, 400, WIDTH)
    expect(calls.onTapRight).not.toHaveBeenCalled()
    expect(calls.onTapCenter).not.toHaveBeenCalled()
  })

  it('bricht ab, sobald der Finger wandert', () => {
    const { calls, g } = setup()
    g.down(400, 400)
    g.move(400 + MOVE_TOLERANCE_PX + 5, 400)
    vi.advanceTimersByTime(LONG_PRESS_MS + 50)
    expect(calls.onLongPress).not.toHaveBeenCalled()
  })

  it('bricht bei einem abgebrochenen Zeigerkontakt ab', () => {
    const { calls, g } = setup()
    g.down(400, 400)
    g.cancel()
    vi.advanceTimersByTime(LONG_PRESS_MS + 50)
    expect(calls.onLongPress).not.toHaveBeenCalled()

    g.up(400, 400, WIDTH)
    expect(calls.onTapCenter).not.toHaveBeenCalled()
  })

  it('löst nicht aus, wenn vorher losgelassen wird', () => {
    const { calls, g } = setup()
    g.down(WIDTH / 2, 400)
    vi.advanceTimersByTime(LONG_PRESS_MS - 50)
    g.up(WIDTH / 2, 400, WIDTH)
    vi.advanceTimersByTime(200)
    expect(calls.onLongPress).not.toHaveBeenCalled()
    expect(calls.onTapCenter).toHaveBeenCalledOnce()
  })
})

describe('Robustheit', () => {
  it('ignoriert Bewegung und Loslassen ohne vorheriges Drücken', () => {
    const { calls, g } = setup()
    g.move(100, 100)
    g.up(100, 100, WIDTH)
    expect(calls.onTapLeft).not.toHaveBeenCalled()
    expect(calls.onSwipeLeft).not.toHaveBeenCalled()
  })

  it('verarbeitet mehrere Gesten nacheinander', () => {
    const { calls, g } = setup()
    g.down(700, 300)
    g.up(300, 300, WIDTH)
    tap(g, WIDTH / 2)
    tap(g, WIDTH - 40)
    expect(calls.onSwipeLeft).toHaveBeenCalledOnce()
    expect(calls.onTapCenter).toHaveBeenCalledOnce()
    expect(calls.onTapRight).toHaveBeenCalledOnce()
  })
})

describe('Flick, Drag-Versatz & Multi-Touch-Schutz (E-82)', () => {
  it('erkennt einen schnellen Flick unterhalb von 60 px', () => {
    let t = 1000
    const calls = {
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      now: () => t,
    }
    const g = createGestureRecognizer(calls)
    g.down(600, 400, 1)
    t += 80 // 35 px / 80 ms = 0.4375 px/ms >= 0.35
    g.up(565, 400, WIDTH, 1)
    expect(calls.onSwipeLeft).toHaveBeenCalledOnce()
  })

  it('wertet langsames kurzes Ziehen nicht als Flick', () => {
    let t = 1000
    const calls = {
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      now: () => t,
    }
    const g = createGestureRecognizer(calls)
    g.down(600, 400, 1)
    t += 200 // 35 px / 200 ms = 0.175 px/ms < 0.35
    g.up(565, 400, WIDTH, 1)
    expect(calls.onSwipeLeft).not.toHaveBeenCalled()
  })

  it('klemmt den horizontalen Drag-Versatz auf ±80 px und setzt beim Loslassen zurück', () => {
    const onDragX = vi.fn()
    const g = createGestureRecognizer({
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      onDragX,
    })
    g.down(600, 400, 1)
    g.move(570, 400, 1, WIDTH, 800)
    expect(onDragX).toHaveBeenLastCalledWith(-30, true)
    g.move(400, 400, 1, WIDTH, 800)
    expect(onDragX).toHaveBeenLastCalledWith(-DRAG_MAX_OFFSET_PX, true)
    g.up(400, 400, WIDTH, 1)
    expect(onDragX).toHaveBeenLastCalledWith(0, false)
  })

  it('löst bei einem zweiten Finger kein Phantom-Wischen aus', () => {
    const calls = {
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      canZoom: () => false,
    }
    const g = createGestureRecognizer(calls)
    g.down(200, 400, 1)
    g.down(900, 400, 2)
    g.up(200, 400, WIDTH, 1)
    g.up(900, 400, WIDTH, 2)
    expect(calls.onSwipeLeft).not.toHaveBeenCalled()
    expect(calls.onSwipeRight).not.toHaveBeenCalled()
    expect(calls.onTapLeft).not.toHaveBeenCalled()
    expect(calls.onTapRight).not.toHaveBeenCalled()
  })
})

describe('Vertikaler Helligkeits-Wisch (E-83)', () => {
  it('regelt ab 40 px in 5-%-Schritten nach oben heller und nach unten dunkler', () => {
    const onBrightnessStart = vi.fn()
    const onBrightnessDelta = vi.fn()
    const onBrightnessEnd = vi.fn()
    const onSwipeLeft = vi.fn()
    const g = createGestureRecognizer({
      onSwipeLeft,
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      onBrightnessStart,
      onBrightnessDelta,
      onBrightnessEnd,
    })

    g.down(600, 500, 1)
    g.move(600, 500 - BRIGHTNESS_THRESHOLD_PX, 1, WIDTH, 800)
    expect(onBrightnessStart).toHaveBeenCalledOnce()
    expect(onBrightnessDelta).toHaveBeenLastCalledWith(BRIGHTNESS_STEP_PERCENT)

    g.move(600, 500 - BRIGHTNESS_THRESHOLD_PX - BRIGHTNESS_STEP_PX, 1, WIDTH, 800)
    expect(onBrightnessDelta).toHaveBeenLastCalledWith(BRIGHTNESS_STEP_PERCENT * 2)

    g.move(600, 500 + BRIGHTNESS_THRESHOLD_PX, 1, WIDTH, 800)
    expect(onBrightnessDelta).toHaveBeenLastCalledWith(-BRIGHTNESS_STEP_PERCENT)

    g.up(600, 500 + BRIGHTNESS_THRESHOLD_PX, WIDTH, 1)
    expect(onBrightnessEnd).toHaveBeenCalledOnce()
    expect(onSwipeLeft).not.toHaveBeenCalled()
  })

  it('startet nicht, wenn canBrightness false liefert (z. B. Nachtmodus)', () => {
    const onBrightnessStart = vi.fn()
    const g = createGestureRecognizer({
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      onBrightnessStart,
      canBrightness: () => false,
    })
    g.down(600, 500, 1)
    g.move(600, 300, 1, WIDTH, 800)
    g.up(600, 300, WIDTH, 1)
    expect(onBrightnessStart).not.toHaveBeenCalled()
  })
})

describe('Temporärer Pinch-to-Zoom (E-84)', () => {
  const lastTransform = (fn: ReturnType<typeof vi.fn>) =>
    fn.mock.calls[fn.mock.calls.length - 1]?.[0]

  it('zoomt auf 2×, erlaubt Pan innerhalb der Grenzen und setzt nach 15 s zurück', () => {
    const onTransform = vi.fn()
    const onSwipeLeft = vi.fn()
    const g = createGestureRecognizer({
      onSwipeLeft,
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      onTransform,
    })

    // Zwei Finger 100 px auseinander → auf 200 px ziehen = 2× Zoom
    g.down(550, 400, 1)
    g.down(650, 400, 2)
    g.move(500, 400, 1, WIDTH, 800)
    g.move(700, 400, 2, WIDTH, 800)
    const zoomed = lastTransform(onTransform)
    expect(zoomed.scale).toBeCloseTo(2, 2)
    expect(zoomed.active).toBe(true)

    // Beide Finger loslassen
    g.up(500, 400, WIDTH, 1)
    g.up(700, 400, WIDTH, 2)
    expect(lastTransform(onTransform).active).toBe(false)
    expect(onSwipeLeft).not.toHaveBeenCalled()

    // 2-Finger-Pan im gezoomten Bild (beide Finger um -150 px nach links schieben)
    g.down(500, 400, 3)
    g.down(700, 400, 4)
    g.move(350, 400, 3, WIDTH, 800)
    g.move(550, 400, 4, WIDTH, 800)
    expect(lastTransform(onTransform).x).toBe(-150)
    g.up(350, 400, WIDTH, 3)
    g.up(550, 400, WIDTH, 4)
    expect(onSwipeLeft).not.toHaveBeenCalled()

    // 1-Finger-Wisch im gezoomten Bild blättert weiter und setzt Zoom zurück
    g.down(600, 400, 5)
    g.move(500, 400, 5, WIDTH, 800)
    g.up(500, 400, WIDTH, 5)
    expect(onSwipeLeft).toHaveBeenCalledTimes(1)
    expect(lastTransform(onTransform)).toEqual({
      scale: 1,
      x: 0,
      y: 0,
      active: false,
    })
  })

  it('klemmt maximalen Zoom auf 4× und schnappt unter 1,05× auf 1× zurück', () => {
    const onTransform = vi.fn()
    const g = createGestureRecognizer({
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      onTransform,
    })

    g.down(600, 400, 1)
    g.down(620, 400, 2)
    g.move(400, 400, 1, WIDTH, 800)
    g.move(820, 400, 2, WIDTH, 800)
    expect(lastTransform(onTransform).scale).toBe(ZOOM_MAX)

    // Wieder zuziehen auf ~1.02×
    g.move(600, 400, 1, WIDTH, 800)
    g.move(605, 400, 2, WIDTH, 800)
    g.up(600, 400, WIDTH, 1)
    g.up(605, 400, WIDTH, 2)
    expect(lastTransform(onTransform)).toEqual({
      scale: 1,
      x: 0,
      y: 0,
      active: false,
    })
  })

  it('setzt den Zoom über resetZoom() sofort zurück (Bildwechsel)', () => {
    const onTransform = vi.fn()
    const g = createGestureRecognizer({
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      onTransform,
    })

    g.down(550, 400, 1)
    g.down(650, 400, 2)
    g.move(500, 400, 1, WIDTH, 800)
    g.move(700, 400, 2, WIDTH, 800)
    g.up(500, 400, WIDTH, 1)
    g.up(700, 400, WIDTH, 2)
    expect(lastTransform(onTransform).scale).toBeCloseTo(2, 2)

    g.resetZoom()
    expect(lastTransform(onTransform)).toEqual({
      scale: 1,
      x: 0,
      y: 0,
      active: false,
    })
  })

  it('schaltet per Pinch-Out auf uncropped um und per Pinch-In oder Timeout zurück (E-101)', () => {
    vi.useFakeTimers()
    try {
      const onTransform = vi.fn()
      const g = createGestureRecognizer({
        onSwipeLeft: vi.fn(),
        onSwipeRight: vi.fn(),
        onTapLeft: vi.fn(),
        onTapCenter: vi.fn(),
        onTapRight: vi.fn(),
        onLongPress: vi.fn(),
        canUnzoom: () => true,
        onTransform,
      })

      // Zwei Finger 300 px auseinander, dann auf 200 px zusammenziehen (0.67 -> Feedback 0.82 <= 0.88)
      g.down(450, 400, 1)
      g.down(750, 400, 2)
      g.move(500, 400, 1, WIDTH, 800)
      g.move(700, 400, 2, WIDTH, 800)
      expect(lastTransform(onTransform).scale).toBeLessThan(1)

      g.up(500, 400, WIDTH, 1)
      g.up(700, 400, WIDTH, 2)
      expect(lastTransform(onTransform)).toEqual({
        scale: 1,
        x: 0,
        y: 0,
        active: false,
        uncropped: true,
      })

      // Nach 15 s Inaktivität automatischer Reset zurück auf cover
      vi.advanceTimersByTime(15_000)
      expect(lastTransform(onTransform)).toEqual({
        scale: 1,
        x: 0,
        y: 0,
        active: false,
      })
    } finally {
      vi.useRealTimers()
    }
  })

  it('beendet uncropped per Pinch-In wieder sauber (E-101)', () => {
    const onTransform = vi.fn()
    const g = createGestureRecognizer({
      onSwipeLeft: vi.fn(),
      onSwipeRight: vi.fn(),
      onTapLeft: vi.fn(),
      onTapCenter: vi.fn(),
      onTapRight: vi.fn(),
      onLongPress: vi.fn(),
      canUnzoom: () => true,
      onTransform,
    })

    g.down(450, 400, 1)
    g.down(750, 400, 2)
    g.move(500, 400, 1, WIDTH, 800)
    g.move(700, 400, 2, WIDTH, 800)
    g.up(500, 400, WIDTH, 1)
    g.up(700, 400, WIDTH, 2)
    expect(lastTransform(onTransform).uncropped).toBe(true)

    // Pinch-In (Auseinanderziehen) kehrt zu cover zurück
    g.down(550, 400, 3)
    g.down(650, 400, 4)
    g.move(500, 400, 3, WIDTH, 800)
    g.move(700, 400, 4, WIDTH, 800)
    g.up(500, 400, WIDTH, 3)
    g.up(700, 400, WIDTH, 4)
    expect(lastTransform(onTransform).uncropped).toBeFalsy()
  })
})
