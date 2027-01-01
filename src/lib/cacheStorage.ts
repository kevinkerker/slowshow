/**
 * Berechnungen für den dynamischen Cache-Größen-Schieberegler und Datenträger (E-99).
 */
import type { CacheStorageStatus, StorageVolume } from './types'

export const GIB = 1024 * 1024 * 1024
export const MIB = 1024 * 1024

export const MIN_CACHE_GB = 0.5
export const CACHE_STEP_GB = 0.5
export const FALLBACK_MAX_GB = 64

/** Sicherheitsreserve: 512 MiB auf dem Gerät, 256 MiB auf einer SD-Karte (E-99). */
export const RESERVE_INTERNAL_BYTES = 512 * MIB
export const RESERVE_SD_BYTES = 256 * MIB

/** Ermittelt den aktuell genutzten Datenträger (oder den ersten verfügbaren). */
export function activeVolume(status: CacheStorageStatus | null): StorageVolume | null {
  if (!status || status.volumes.length === 0) return null
  return (
    status.volumes.find((v) => v.id === status.currentVolumeId) ??
    status.volumes[0] ??
    null
  )
}

/**
 * Maximal wählbare Cache-Größe in GB auf dem aktiven Datenträger.
 *
 * `floor((cacheBytes + freeBytes - reserveBytes) / GiB)` mit Sicherheitsreserve
 * (512 MiB intern, 256 MiB SD). Ist `totalBytes === 0` (Kapazität unbekannt),
 * greift der Fallback von 64 GB. Mindestens 0,5 GB.
 */
export function computeMaxCacheGb(
  volume: StorageVolume | null | undefined,
  cacheBytes: number,
): number {
  if (!volume || volume.totalBytes <= 0) return FALLBACK_MAX_GB
  const reserve = volume.removable ? RESERVE_SD_BYTES : RESERVE_INTERNAL_BYTES
  const usable = Math.max(0, cacheBytes + volume.freeBytes - reserve)
  const floored = Math.floor(usable / GIB)
  return Math.max(MIN_CACHE_GB, floored)
}

/** Wandelt konfigurierte Bytes in den nächsten gültigen Schieberegler-Wert in GB um. */
export function bytesToSliderGb(bytes: number, maxGb: number): number {
  const effectiveMax = Math.max(MIN_CACHE_GB, maxGb)
  const raw = bytes / GIB
  const snapped = Math.round(raw / CACHE_STEP_GB) * CACHE_STEP_GB
  return Math.min(effectiveMax, Math.max(MIN_CACHE_GB, snapped))
}

/** Wandelt den Schieberegler-Wert in GB zurück in Bytes. */
export function sliderGbToBytes(gb: number): number {
  return Math.round(gb * GIB)
}

/** Formatiert einen Schieberegler-Wert („512 MB“, „2 GB“, „4,5 GB“). */
export function formatCacheGb(gb: number, locale = 'de-DE'): string {
  if (gb < 1) return `${Math.round(gb * 1024)} MB`
  const digits = Number.isInteger(gb) ? 0 : 1
  return `${gb.toLocaleString(locale, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  })} GB`
}
