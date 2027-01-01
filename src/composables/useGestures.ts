/**
 * Gestenerkennung für die Diashow (FA-41, FA-43, E-18, E-82 bis E-84).
 *
 * Bedienung:
 *
 * ```text
 *   ┌───────────┬───────────┬───────────┐
 *   │  zurück   │  Pause    │  weiter   │   Tippen
 *   └───────────┴───────────┴───────────┘
 *        ← wischen: weiter   wischen: zurück →   (ab 60 px oder Flick ≥ 0,35 px/ms, E-82)
 *        ↑ / ↓ wischen: Displayhelligkeit ±5 %   (ab 40 px, E-83)
 *        2 Finger aufziehen: Zoom 1×–4× + Pan    (Auto-Reset 15 s / Bildwechsel, E-84)
 *        lang drücken: Einstellungen
 * ```
 *
 * Ist eine Smart-Home-Oberfläche eingetragen, öffnet die Mitte sie statt zu
 * pausieren (FA-46, E-73). Das entscheidet nicht die Erkennung hier, sondern
 * der Handler in `SlideshowView.vue` — die Geste bleibt dieselbe.
 *
 * Als reine Funktion über Pointer-Ereignisse mit `pointerId`-Tracking
 * geschrieben, damit sich alle Schwellwerte und Multi-Touch-Fälle ohne
 * Touchgerät deterministisch testen lassen.
 */

/** Ab dieser Strecke gilt es als Wischen, nicht als Tippen. */
export const SWIPE_THRESHOLD_PX = 40
/** Mindeststrecke für einen schnellen Flick (E-82). */
export const FLICK_MIN_PX = 24
/** Mindestgeschwindigkeit für einen schnellen Flick in px/ms (E-82). */
export const FLICK_VELOCITY_PX_PER_MS = 0.25
/** Maximale Dauer eines Flicks in ms (E-82). */
export const FLICK_MAX_MS = 350
/** Maximaler visueller Drag-Versatz beim horizontalen Ziehen (E-82). */
export const DRAG_MAX_OFFSET_PX = 80
/** Mindest-Abstandsänderung (px), bevor ein 2-Finger-Pinch Zoom aktiviert. */
export const PINCH_ACTIVATION_PX = 24
/** So weit darf sich der Finger bewegen, ohne den langen Druck abzubrechen. */
export const MOVE_TOLERANCE_PX = 12
/** Ab hier zählt es als langer Druck. */
export const LONG_PRESS_MS = 650

/** Ab dieser vertikalen Strecke greift die Helligkeitsregelung (E-83). */
export const BRIGHTNESS_THRESHOLD_PX = 40
/** Vertikale Strecke je 5-%-Helligkeitsschritt (E-83). */
export const BRIGHTNESS_STEP_PX = 24
/** Schrittweite der Helligkeitsregelung in Prozentpunkten (E-83). */
export const BRIGHTNESS_STEP_PERCENT = 5

/** Grenzen für temporären Pinch-to-Zoom (E-84). */
export const ZOOM_MIN = 1
export const ZOOM_MAX = 4
/** Darunter schnappt der Zoom beim Loslassen wieder auf 1× zurück (E-84). */
export const ZOOM_SNAP_RESET = 1.2
/** Subtiles Gummiband-Minimum beim Herauszoomen aus „Ausfüllen“ (E-101). */
export const ZOOM_OUT_FEEDBACK_MIN = 0.82
/** Schwelle, ab der Pinch-Out das unbeschnittene Bild aufdeckt (E-101). */
export const ZOOM_OUT_TRIGGER = 0.88
/** Inaktivitätszeit bis zum automatischen Zoom-Reset (E-84). */
export const ZOOM_RESET_MS = 15_000

/**
 * Anteil der seitlichen Tippzonen an der Bildschirmbreite.
 *
 * Drittel sind die verbreitete Aufteilung (E-Book-Leser machen es genauso) und
 * damit die am wenigsten überraschende. Die Mitte bleibt großzügig — Pause ist
 * die harmlose Aktion, ein Fehlgriff dorthin ist folgenlos.
 */
export const SIDE_ZONE_FRACTION = 1 / 3

export type TapZone = 'left' | 'center' | 'right'

/** Transformationszustand für Drag-Versatz (E-82), Pinch-to-Zoom (E-84) und Pinch-Out (E-101). */
export interface StageTransform {
  scale: number
  x: number
  y: number
  /** `true`, solange ein Finger aktiv zieht — dann ohne CSS-Übergang. */
  active: boolean
  /** `true`, wenn per Pinch-Out temporär das unbeschnittene Originalbild gezeigt wird (E-101). */
  uncropped?: boolean
}

export const IDENTITY_TRANSFORM: StageTransform = {
  scale: 1,
  x: 0,
  y: 0,
  active: false,
}

/** In welcher Zone liegt ein Tipp? */
export function tapZone(x: number, width: number): TapZone {
  // Unbekannte Breite: alles gilt als Mitte, damit ein Tipp nicht
  // versehentlich weiterschaltet.
  if (!Number.isFinite(width) || width <= 0) return 'center'

  const side = width * SIDE_ZONE_FRACTION
  if (x < side) return 'left'
  if (x > width - side) return 'right'
  return 'center'
}

function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v))
}

function clampPan(
  scale: number,
  x: number,
  y: number,
  width: number,
  height: number,
): { x: number; y: number } {
  if (scale <= 1) return { x: 0, y: 0 }
  if (width > 0 && height > 0) {
    const maxX = ((scale - 1) * width) / 2
    const maxY = ((scale - 1) * height) / 2
    return { x: clamp(x, -maxX, maxX), y: clamp(y, -maxY, maxY) }
  }
  return { x, y }
}

interface Point {
  x: number
  y: number
}

function distance(a: Point, b: Point): number {
  return Math.hypot(b.x - a.x, b.y - a.y)
}

function midpoint(a: Point, b: Point): Point {
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }
}

export interface GestureHandlers {
  onSwipeLeft: () => void
  onSwipeRight: () => void
  /** Tipp links — ein Bild zurück. */
  onTapLeft: () => void
  /** Tipp in die Mitte — Pause bzw. weiter, mit Adresse die Smart-Home-Ansicht (FA-46). */
  onTapCenter: () => void
  /** Tipp rechts — ein Bild weiter. */
  onTapRight: () => void
  onLongPress: () => void
  /** Subtiler 1:1-Drag-Versatz beim horizontalen Ziehen (E-82). */
  onDragX?: (offsetPx: number, active: boolean) => void
  /** Beginn eines vertikalen Helligkeits-Wischs (E-83). */
  onBrightnessStart?: () => void
  /** Relativer Helligkeits-Delta in 5-%-Schritten seit Gestenbeginn (E-83). */
  onBrightnessDelta?: (deltaPercent: number) => void
  /** Ende des vertikalen Helligkeits-Wischs (E-83). */
  onBrightnessEnd?: () => void
  /** Aktueller Zoom-/Pan-Zustand der Bühne (E-84). */
  onTransform?: (transform: StageTransform) => void
  /** Darf vertikales Helligkeits-Wischen starten? (z. B. nur im aktiven Zustand) */
  canBrightness?: () => boolean
  /** Darf Pinch-to-Zoom starten? (z. B. nur im aktiven Zustand mit Bildern) */
  canZoom?: () => boolean
  /** Darf Pinch-Out das unbeschnittene Originalbild aufdecken (nur bei `fitMode === 'cover'`, E-101)? */
  canUnzoom?: () => boolean
  /** Zeitquelle für Flick-Erkennung (Standard `Date.now`, in Tests überschreibbar). */
  now?: () => number
}

export interface GestureState {
  down: (x: number, y: number, pointerId?: number) => void
  move: (x: number, y: number, pointerId?: number, width?: number, height?: number) => void
  /** `width` ist die Breite der Bedienfläche — daraus ergibt sich die Tippzone. */
  up: (x: number, y: number, width: number, pointerId?: number) => void
  cancel: (pointerId?: number) => void
  /** Setzt einen aktiven Pinch-Zoom sofort auf 1× zurück (z. B. bei Bildwechsel, E-84). */
  resetZoom: () => void
}

type Mode = 'idle' | 'pending' | 'drag-x' | 'brightness' | 'pinch' | 'pan' | 'ignored'

export function createGestureRecognizer(handlers: GestureHandlers): GestureState {
  const now = handlers.now ?? (() => Date.now())
  const canBrightness = handlers.canBrightness ?? (() => true)
  const canZoom = handlers.canZoom ?? (() => true)
  const canUnzoom = handlers.canUnzoom ?? (() => false)

  const pointers = new Map<number, Point>()
  let mode: Mode = 'idle'
  let primaryId: number | null = null
  let startX = 0
  let startY = 0
  let lastX = 0
  let startTime = 0
  let pinchMoved = false
  let longPressFired = false
  let longPressTimer: ReturnType<typeof setTimeout> | null = null

  // Vertikaler Helligkeits-Wisch (E-83)
  let lastBrightnessDelta = 0

  // Pinch-to-Zoom & Pan (E-84) + Pinch-Out (E-101)
  let zoomScale = 1
  let zoomX = 0
  let zoomY = 0
  let uncropped = false
  let pinchStartedUncropped = false
  let pinchWasActive = false
  let pinchStartDist = 1
  let pinchStartMid: Point = { x: 0, y: 0 }
  let pinchStartScale = 1
  let pinchStartX = 0
  let pinchStartY = 0
  let panStartX = 0
  let panStartY = 0
  let zoomResetTimer: ReturnType<typeof setTimeout> | null = null

  function clearLongPressTimer() {
    if (longPressTimer) clearTimeout(longPressTimer)
    longPressTimer = null
  }

  function clearZoomResetTimer() {
    if (zoomResetTimer) clearTimeout(zoomResetTimer)
    zoomResetTimer = null
  }

  function emitTransform(active: boolean) {
    handlers.onTransform?.(
      uncropped
        ? { scale: zoomScale, x: zoomX, y: zoomY, active, uncropped: true }
        : { scale: zoomScale, x: zoomX, y: zoomY, active },
    )
  }

  function resetZoomInternal() {
    clearZoomResetTimer()
    if (zoomScale === 1 && zoomX === 0 && zoomY === 0 && !uncropped) return
    zoomScale = 1
    zoomX = 0
    zoomY = 0
    uncropped = false
    emitTransform(false)
  }

  function scheduleZoomReset() {
    clearZoomResetTimer()
    if (zoomScale <= 1 && !uncropped) return
    zoomResetTimer = setTimeout(() => {
      if (pointers.size === 0) {
        resetZoomInternal()
      }
    }, ZOOM_RESET_MS)
  }

  function finishZoomGesture() {
    if (!uncropped && canUnzoom() && zoomScale <= ZOOM_OUT_TRIGGER) {
      uncropped = true
      zoomScale = 1
      zoomX = 0
      zoomY = 0
      emitTransform(false)
      scheduleZoomReset()
      return
    }
    if (uncropped) {
      zoomScale = 1
      zoomX = 0
      zoomY = 0
      emitTransform(false)
      scheduleZoomReset()
      return
    }
    if (zoomScale <= ZOOM_SNAP_RESET) {
      zoomScale = 1
      zoomX = 0
      zoomY = 0
      clearZoomResetTimer()
      emitTransform(false)
    } else {
      emitTransform(false)
      scheduleZoomReset()
    }
  }

  function abortSingleFingerMode() {
    clearLongPressTimer()
    if (mode === 'drag-x') {
      handlers.onDragX?.(0, false)
    } else if (mode === 'brightness') {
      handlers.onBrightnessEnd?.()
    }
  }

  function beginPinch() {
    const pts = [...pointers.values()]
    if (pts.length < 2) return
    abortSingleFingerMode()
    clearZoomResetTimer()
    mode = 'pinch'
    pinchWasActive = true
    pinchStartDist = Math.max(1, distance(pts[0], pts[1]))
    pinchStartMid = midpoint(pts[0], pts[1])
    pinchStartScale = zoomScale
    pinchStartX = zoomX
    pinchStartY = zoomY
    pinchStartedUncropped = uncropped
    pinchMoved = zoomScale > 1
    if (pinchMoved) emitTransform(true)
  }

  return {
    down(x, y, pointerId = 0) {
      pointers.set(pointerId, { x, y })

      // Erster Finger: immer normale Geste (1 Finger blättert immer; Verschieben
      // im Zoom erfolgt ausschließlich mit 2 Fingern gemeinsam mit Pinch).
      if (pointers.size === 1) {
        primaryId = pointerId
        startX = x
        startY = y
        lastX = x
        startTime = now()
        longPressFired = false
        lastBrightnessDelta = 0
        clearLongPressTimer()

        mode = 'pending'
        longPressTimer = setTimeout(() => {
          if (mode !== 'pending' || pointers.size !== 1) return
          longPressFired = true
          mode = 'ignored'
          handlers.onLongPress()
        }, LONG_PRESS_MS)
        return
      }

      // Zweiter Finger: startet Pinch-to-Zoom (wenn erlaubt) oder bricht die
      // Ein-Finger-Geste sauber ab, damit kein Phantom-Wischen entsteht (E-82).
      if (pointers.size === 2 && canZoom()) {
        beginPinch()
      } else {
        abortSingleFingerMode()
        mode = 'ignored'
      }
    },

    move(x, y, pointerId = 0, width = 0, height = 0) {
      if (!pointers.has(pointerId)) return
      pointers.set(pointerId, { x, y })

      if (mode === 'pinch') {
        const pts = [...pointers.values()]
        if (pts.length < 2) return
        const d = distance(pts[0], pts[1])
        const m = midpoint(pts[0], pts[1])
        if (!pinchMoved && Math.abs(d - pinchStartDist) < PINCH_ACTIVATION_PX) {
          return
        }
        pinchMoved = true
        if (pinchStartedUncropped) {
          if (d > pinchStartDist + PINCH_ACTIVATION_PX) {
            uncropped = false
            pinchStartedUncropped = false
            pinchStartDist = Math.max(1, d)
            pinchStartMid = m
            pinchStartScale = 1
            pinchStartX = 0
            pinchStartY = 0
            zoomScale = 1
            zoomX = 0
            zoomY = 0
            emitTransform(true)
          }
          return
        }
        const rawScale = pinchStartScale * (d / pinchStartDist)
        const minScale = pinchStartScale <= 1 && canUnzoom() ? ZOOM_OUT_FEEDBACK_MIN : ZOOM_MIN
        const nextScale = clamp(rawScale, minScale, ZOOM_MAX)
        const rawX = pinchStartX + (m.x - pinchStartMid.x)
        const rawY = pinchStartY + (m.y - pinchStartMid.y)
        const clamped = clampPan(nextScale, rawX, rawY, width, height)
        zoomScale = nextScale
        zoomX = clamped.x
        zoomY = clamped.y
        emitTransform(true)
        return
      }

      if (mode === 'pan') {
        if (pointerId !== primaryId) return
        const clamped = clampPan(
          zoomScale,
          panStartX + (x - startX),
          panStartY + (y - startY),
          width,
          height,
        )
        zoomX = clamped.x
        zoomY = clamped.y
        emitTransform(true)
        return
      }

      if (pointerId !== primaryId) return
      lastX = x
      const dx = x - startX
      const dy = y - startY

      if (mode === 'pending') {
        if (Math.abs(dx) > MOVE_TOLERANCE_PX || Math.abs(dy) > MOVE_TOLERANCE_PX) {
          clearLongPressTimer()
        }
        // Horizontales Ziehen ab MOVE_TOLERANCE_PX mit subtilem Drag-Versatz (E-82).
        if (Math.abs(dx) > MOVE_TOLERANCE_PX && Math.abs(dx) > Math.abs(dy)) {
          mode = 'drag-x'
          handlers.onDragX?.(clamp(dx, -DRAG_MAX_OFFSET_PX, DRAG_MAX_OFFSET_PX), true)
          return
        }
        // Vertikaler Helligkeits-Wisch ab BRIGHTNESS_THRESHOLD_PX (E-83).
        if (
          canBrightness() &&
          Math.abs(dy) >= BRIGHTNESS_THRESHOLD_PX &&
          Math.abs(dy) > Math.abs(dx)
        ) {
          mode = 'brightness'
          handlers.onBrightnessStart?.()
          const signed = startY - y
          const beyond = Math.abs(signed) - BRIGHTNESS_THRESHOLD_PX
          const steps = Math.floor(beyond / BRIGHTNESS_STEP_PX) + 1
          lastBrightnessDelta = Math.sign(signed) * steps * BRIGHTNESS_STEP_PERCENT
          handlers.onBrightnessDelta?.(lastBrightnessDelta)
          return
        }
        return
      }

      if (mode === 'drag-x') {
        handlers.onDragX?.(clamp(dx, -DRAG_MAX_OFFSET_PX, DRAG_MAX_OFFSET_PX), true)
        return
      }

      if (mode === 'brightness') {
        const signed = startY - y
        const beyond = Math.abs(signed) - BRIGHTNESS_THRESHOLD_PX
        const steps = beyond >= 0 ? Math.floor(beyond / BRIGHTNESS_STEP_PX) + 1 : 0
        const delta = Math.sign(signed) * steps * BRIGHTNESS_STEP_PERCENT
        if (delta !== lastBrightnessDelta) {
          lastBrightnessDelta = delta
          handlers.onBrightnessDelta?.(delta)
        }
      }
    },

    up(x, y, width, pointerId = 0) {
      if (!pointers.has(pointerId)) return
      pointers.delete(pointerId)

      if (mode === 'pinch') {
        if (pointers.size === 0) {
          pinchWasActive = false
          finishZoomGesture()
          mode = 'idle'
          primaryId = null
        } else {
          // Zweiter Finger noch unten — dessen Loslassen darf keinen Tipp/Wisch
          // auslösen (E-82).
          mode = 'ignored'
        }
        return
      }

      if (mode === 'pan') {
        if (pointers.size === 0) {
          finishZoomGesture()
          mode = 'idle'
          primaryId = null
        }
        return
      }

      if (mode === 'ignored') {
        if (pointers.size === 0) {
          if (pinchWasActive || zoomScale > 1 || uncropped) {
            pinchWasActive = false
            finishZoomGesture()
          }
          mode = 'idle'
          primaryId = null
          longPressFired = false
        }
        return
      }

      if (mode === 'brightness') {
        if (pointers.size === 0) {
          handlers.onBrightnessEnd?.()
          mode = 'idle'
          primaryId = null
        }
        return
      }

      const wasDragX = mode === 'drag-x'
      const wasPending = mode === 'pending'
      if (pointers.size === 0) {
        clearLongPressTimer()
        mode = 'idle'
        primaryId = null
      }

      if (wasDragX) {
        handlers.onDragX?.(0, false)
      }

      if (longPressFired || (!wasPending && !wasDragX)) return

      const dx = x - startX
      const dy = y - startY
      const dt = now() - startTime
      const isFlick =
        dt > 0 &&
        dt <= FLICK_MAX_MS &&
        Math.abs(dx) >= FLICK_MIN_PX &&
        Math.abs(dx) / dt >= FLICK_VELOCITY_PX_PER_MS

      // Waagerechte Bewegung: Distanz (40 px) oder schneller Flick (E-82).
      // War die Achse bereits als `drag-x` gelockt, kippt leichtes vertikales
      // Abdriften am Ende den Wisch nicht mehr ab.
      const horizontalOk = wasDragX || Math.abs(dx) > Math.abs(dy)
      if ((Math.abs(dx) >= SWIPE_THRESHOLD_PX || isFlick) && horizontalOk) {
        if (zoomScale > 1 || uncropped) resetZoomInternal()
        if (dx < 0) handlers.onSwipeLeft()
        else handlers.onSwipeRight()
        return
      }

      if (Math.abs(dx) < MOVE_TOLERANCE_PX && Math.abs(dy) < MOVE_TOLERANCE_PX) {
        switch (tapZone(x, width)) {
          case 'left':
            handlers.onTapLeft()
            break
          case 'right':
            handlers.onTapRight()
            break
          default:
            handlers.onTapCenter()
        }
      }
    },

    cancel(pointerId) {
      const wasDragX = mode === 'drag-x'
      const dragDx = lastX - startX
      if (pointerId !== undefined) {
        pointers.delete(pointerId)
        if (pointers.size > 0) return
      } else {
        pointers.clear()
      }
      abortSingleFingerMode()
      if (wasDragX && Math.abs(dragDx) >= SWIPE_THRESHOLD_PX) {
        if (zoomScale > 1 || uncropped) resetZoomInternal()
        mode = 'idle'
        primaryId = null
        longPressFired = false
        if (dragDx < 0) handlers.onSwipeLeft()
        else handlers.onSwipeRight()
        return
      }
      if (zoomScale > 1 || uncropped) finishZoomGesture()
      mode = 'idle'
      primaryId = null
      longPressFired = false
    },

    resetZoom() {
      resetZoomInternal()
    },
  }
}
