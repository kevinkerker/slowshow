/**
 * Versionsvergleich und Release-Highlights für das „Was ist neu?"-Popup.
 *
 * Reine Logik ohne Vue-Abhängigkeit, damit Erstinstallation, Updates und
 * manuelle Ansicht unabhängig testbar sind.
 */

export const LAST_SEEN_VERSION_KEY = 'slowshow:lastSeenVersion'

export interface ReleaseHighlight {
  titleKey: string
  bodyKey: string
}

export interface ReleaseNote {
  /** Minor- oder Patch-Version, z. B. "1.7". Neueste zuerst in RELEASE_NOTES. */
  version: string
  items: readonly ReleaseHighlight[]
}

export const RELEASE_NOTES: readonly ReleaseNote[] = [
  {
    version: '1.10',
    items: [
      {
        titleKey: 'whatsNew.v1_10.sdCardCacheTitle',
        bodyKey: 'whatsNew.v1_10.sdCardCacheBody',
      },
      {
        titleKey: 'whatsNew.v1_10.openFreeMapTitle',
        bodyKey: 'whatsNew.v1_10.openFreeMapBody',
      },
      {
        titleKey: 'whatsNew.v1_10.pinchOutUncropTitle',
        bodyKey: 'whatsNew.v1_10.pinchOutUncropBody',
      },
      {
        titleKey: 'whatsNew.v1_10.displaySharpCacheTitle',
        bodyKey: 'whatsNew.v1_10.displaySharpCacheBody',
      },
      {
        titleKey: 'whatsNew.v1_10.videoAndMomentTitle',
        bodyKey: 'whatsNew.v1_10.videoAndMomentBody',
      },
    ],
  },
  {
    version: '1.9',
    items: [
      {
        titleKey: 'whatsNew.v1_9.smartCropTitle',
        bodyKey: 'whatsNew.v1_9.smartCropBody',
      },
      {
        titleKey: 'whatsNew.v1_9.blurredBackdropTitle',
        bodyKey: 'whatsNew.v1_9.blurredBackdropBody',
      },
      {
        titleKey: 'whatsNew.v1_9.rotateImageTitle',
        bodyKey: 'whatsNew.v1_9.rotateImageBody',
      },
      {
        titleKey: 'whatsNew.v1_9.momentLimitTitle',
        bodyKey: 'whatsNew.v1_9.momentLimitBody',
      },
      {
        titleKey: 'whatsNew.v1_9.videoAutoplayTitle',
        bodyKey: 'whatsNew.v1_9.videoAutoplayBody',
      },
    ],
  },
  {
    version: '1.8',
    items: [
      {
        titleKey: 'whatsNew.v1_8.momentStripTitle',
        bodyKey: 'whatsNew.v1_8.momentStripBody',
      },
      {
        titleKey: 'whatsNew.v1_8.twoStepTapTitle',
        bodyKey: 'whatsNew.v1_8.twoStepTapBody',
      },
      {
        titleKey: 'whatsNew.v1_8.whatsNewPopupTitle',
        bodyKey: 'whatsNew.v1_8.whatsNewPopupBody',
      },
    ],
  },
  {
    version: '1.7',
    items: [
      {
        titleKey: 'whatsNew.v1_7.overlayLayoutTitle',
        bodyKey: 'whatsNew.v1_7.overlayLayoutBody',
      },
      {
        titleKey: 'whatsNew.v1_7.overlaySizesTitle',
        bodyKey: 'whatsNew.v1_7.overlaySizesBody',
      },
    ],
  },
  {
    version: '1.6',
    items: [
      {
        titleKey: 'whatsNew.v1_6.geoLocationTitle',
        bodyKey: 'whatsNew.v1_6.geoLocationBody',
      },
      {
        titleKey: 'whatsNew.v1_6.osmMapTitle',
        bodyKey: 'whatsNew.v1_6.osmMapBody',
      },
    ],
  },
  {
    version: '1.5',
    items: [
      {
        titleKey: 'whatsNew.v1_5.videoPlaybackTitle',
        bodyKey: 'whatsNew.v1_5.videoPlaybackBody',
      },
      {
        titleKey: 'whatsNew.v1_5.videoPerSourceTitle',
        bodyKey: 'whatsNew.v1_5.videoPerSourceBody',
      },
    ],
  },
  {
    version: '1.4',
    items: [
      {
        titleKey: 'whatsNew.v1_4.overlayModesTitle',
        bodyKey: 'whatsNew.v1_4.overlayModesBody',
      },
      {
        titleKey: 'whatsNew.v1_4.subfolderSearchTitle',
        bodyKey: 'whatsNew.v1_4.subfolderSearchBody',
      },
      {
        titleKey: 'whatsNew.v1_4.touchGesturesTitle',
        bodyKey: 'whatsNew.v1_4.touchGesturesBody',
      },
    ],
  },
]

export type ParsedVersion = readonly [number, number, number]

/**
 * Zerlegt eine SemVer-Zeichenkette (`"1.7"`, `"1.7.0"`, `"v1.5.1-rc.1"`) in
 * `[major, minor, patch]`. Liefert `null` bei ungültiger Eingabe.
 */
export function parseVersion(raw: string): ParsedVersion | null {
  const cleaned = raw.trim().replace(/^v/i, '').split(/[-+]/, 1)[0]
  if (!cleaned) return null
  const parts = cleaned.split('.')
  if (parts.length < 2 || parts.length > 3) return null
  const nums = parts.map((p) => (/^\d+$/.test(p) ? Number(p) : Number.NaN))
  if (nums.some((n) => !Number.isFinite(n))) return null
  return [nums[0], nums[1], nums[2] ?? 0]
}

/** Vergleicht zwei Versionen: `< 0` wenn `a < b`, `0` wenn gleich, `> 0` wenn `a > b`. */
export function compareVersions(a: string, b: string): number {
  const pa = parseVersion(a)
  const pb = parseVersion(b)
  if (!pa || !pb) return 0
  for (let i = 0; i < 3; i++) {
    if (pa[i] !== pb[i]) return pa[i] < pb[i] ? -1 : 1
  }
  return 0
}

function defaultStorage(): Storage | null {
  try {
    return typeof localStorage !== 'undefined' ? localStorage : null
  } catch {
    return null
  }
}

export function getLastSeenVersion(
  storage: Pick<Storage, 'getItem'> | null = defaultStorage(),
): string | null {
  if (!storage) return null
  try {
    const val = storage.getItem(LAST_SEEN_VERSION_KEY)?.trim()
    return val ? val : null
  } catch {
    return null
  }
}

export function setLastSeenVersion(
  version: string,
  storage: Pick<Storage, 'setItem'> | null = defaultStorage(),
): void {
  if (!storage || !version.trim()) return
  try {
    storage.setItem(LAST_SEEN_VERSION_KEY, version.trim())
  } catch {
    // Private-Browsing oder gesperrter Speicher: kein harter Fehler.
  }
}

/**
 * Liefert alle Release-Einträge, die neuer als `lastSeenVersion` und höchstens
 * so neu wie `currentVersion` sind (neueste zuerst).
 */
export function getReleasesSince(
  lastSeenVersion: string,
  currentVersion: string,
  notes: readonly ReleaseNote[] = RELEASE_NOTES,
): ReleaseNote[] {
  if (!parseVersion(lastSeenVersion) || !parseVersion(currentVersion)) return []
  if (compareVersions(currentVersion, lastSeenVersion) <= 0) return []

  return notes.filter(
    (note) =>
      compareVersions(note.version, lastSeenVersion) > 0 &&
      compareVersions(note.version, currentVersion) <= 0,
  )
}

/**
 * Liefert für den manuellen Aufruf in den Einstellungen den Eintrag der
 * aktuellen Version (oder den jüngsten Eintrag bis einschließlich dieser
 * Version).
 */
export function getCurrentReleaseNotes(
  currentVersion: string,
  notes: readonly ReleaseNote[] = RELEASE_NOTES,
): ReleaseNote[] {
  if (notes.length === 0) return []
  const parsed = parseVersion(currentVersion)
  if (!parsed) return [notes[0]]

  const minor = `${parsed[0]}.${parsed[1]}`
  const exact = notes.find((n) => n.version === currentVersion.trim() || n.version === minor)
  if (exact) return [exact]

  const latest = notes.find((n) => compareVersions(n.version, currentVersion) <= 0)
  return [latest ?? notes[0]]
}

/**
 * Prüft beim App-Start, ob ein „Was ist neu?"-Popup erscheinen soll:
 * - Erstinstallation (kein Eintrag im Speicher): Version still merken, `[]`.
 * - Gleiche Version oder Downgrade: `[]`.
 * - Echtes Update ohne neue Einträge (z. B. reiner Patch): Version still
 *   aktualisieren, `[]`.
 * - Echtes Update mit neuen Einträgen: Einträge zurückgeben; `lastSeenVersion`
 *   wird erst beim Schließen des Modals aktualisiert.
 */
export function checkWhatsNew(
  currentVersion: string,
  storage: Pick<Storage, 'getItem' | 'setItem'> | null = defaultStorage(),
  notes: readonly ReleaseNote[] = RELEASE_NOTES,
): ReleaseNote[] {
  if (!parseVersion(currentVersion)) return []

  const lastSeen = getLastSeenVersion(storage)
  if (!lastSeen) {
    setLastSeenVersion(currentVersion, storage)
    return []
  }

  if (compareVersions(currentVersion, lastSeen) <= 0) return []

  const releases = getReleasesSince(lastSeen, currentVersion, notes)
  if (releases.length === 0) {
    setLastSeenVersion(currentVersion, storage)
    return []
  }

  return releases
}
