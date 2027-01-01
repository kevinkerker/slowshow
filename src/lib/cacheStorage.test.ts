import { describe, expect, it } from 'vitest'
import {
  FALLBACK_MAX_GB,
  GIB,
  MIB,
  MIN_CACHE_GB,
  activeVolume,
  bytesToSliderGb,
  computeMaxCacheGb,
  formatCacheGb,
  sliderGbToBytes,
} from './cacheStorage'
import type { CacheStorageStatus, StorageVolume } from './types'

function vol(partial: Partial<StorageVolume> = {}): StorageVolume {
  return {
    id: 'device',
    path: '/data/files',
    removable: false,
    ready: true,
    label: 'Internal',
    freeBytes: 10 * GIB,
    totalBytes: 32 * GIB,
    ...partial,
  }
}

describe('cacheStorage slider math', () => {
  it('uses fallback 64 GB when volume is missing or totalBytes is 0', () => {
    expect(computeMaxCacheGb(null, 0)).toBe(FALLBACK_MAX_GB)
    expect(computeMaxCacheGb(vol({ totalBytes: 0, freeBytes: 0 }), 0)).toBe(FALLBACK_MAX_GB)
  })

  it('subtracts 512 MiB reserve for internal storage', () => {
    // 1 GB cache + 10 GB free - 0.5 GB reserve = 10.5 GB -> floor = 10 GB
    expect(computeMaxCacheGb(vol({ removable: false, freeBytes: 10 * GIB }), 1 * GIB)).toBe(10)
    // 0 cache + 10 GB free - 0.5 GB reserve = 9.5 GB -> floor = 9 GB
    expect(computeMaxCacheGb(vol({ removable: false, freeBytes: 10 * GIB }), 0)).toBe(9)
  })

  it('subtracts 256 MiB reserve for removable SD card', () => {
    // 0 cache + 10 GB free - 256 MiB = 9.75 GB -> floor = 9 GB
    expect(computeMaxCacheGb(vol({ removable: true, freeBytes: 10 * GIB }), 0)).toBe(9)
    // 256 MiB cache + 10 GB free - 256 MiB = 10 GB -> floor = 10 GB
    expect(computeMaxCacheGb(vol({ removable: true, freeBytes: 10 * GIB }), 256 * MIB)).toBe(10)
  })

  it('clamps minimum maxCacheGb to 0.5 GB even when disk is nearly full', () => {
    expect(computeMaxCacheGb(vol({ freeBytes: 100 * MIB }), 0)).toBe(MIN_CACHE_GB)
  })

  it('snaps bytes to 0.5 GB steps and clamps to [0.5, maxGb]', () => {
    expect(bytesToSliderGb(2 * GIB, 16)).toBe(2)
    expect(bytesToSliderGb(2.4 * GIB, 16)).toBe(2.5)
    expect(bytesToSliderGb(0.1 * GIB, 16)).toBe(0.5)
    expect(bytesToSliderGb(32 * GIB, 12)).toBe(12)
  })

  it('converts slider GB back to exact GiB bytes', () => {
    expect(sliderGbToBytes(0.5)).toBe(512 * MIB)
    expect(sliderGbToBytes(4)).toBe(4 * GIB)
  })

  it('formats sub-GB as MB and whole/half GB cleanly', () => {
    expect(formatCacheGb(0.5, 'de-DE')).toBe('512 MB')
    expect(formatCacheGb(2, 'de-DE')).toBe('2 GB')
    expect(formatCacheGb(4.5, 'de-DE')).toBe('4,5 GB')
    expect(formatCacheGb(4.5, 'en-US')).toBe('4.5 GB')
  })

  it('picks the current volume from status', () => {
    const status: CacheStorageStatus = {
      currentVolumeId: 'SD-1',
      missingSd: false,
      moving: false,
      cacheBytes: 0,
      volumes: [vol({ id: 'device' }), vol({ id: 'SD-1', removable: true, label: 'SD Card' })],
    }
    expect(activeVolume(status)?.id).toBe('SD-1')
    expect(activeVolume(null)).toBeNull()
  })
})
