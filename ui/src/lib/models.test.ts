import { describe, expect, it } from 'vitest'
import { actions, disabled, downloading, formatSize, formatSpeed, percent } from './models'

describe('actions', () => {
  it('offers Scarica on a missing model, unless another one downloads', () => {
    expect(actions({ kind: 'missing' }, false, false)).toEqual(['download'])
    expect(actions({ kind: 'missing' }, false, true)).toEqual([])
  })

  it('offers Riprendi and Annulla on a stopped download', () => {
    expect(actions({ kind: 'partial', bytes: 10 }, false, false)).toEqual(['resume', 'cancel'])
    expect(actions({ kind: 'partial', bytes: 10 }, false, true)).toEqual(['cancel'])
  })

  it('offers Annulla while downloading', () => {
    expect(actions({ kind: 'downloading', bytes: 1, speed: 1 }, false, true)).toEqual(['cancel'])
  })

  it('keeps Elimina on the active model, disabled', () => {
    expect(actions({ kind: 'ready' }, true, false)).toEqual(['delete'])
    expect(disabled('delete', true)).toBe(true)
    expect(actions({ kind: 'ready' }, false, false)).toEqual(['use', 'delete'])
    expect(disabled('delete', false)).toBe(false)
  })

  it('offers Riscarica on a corrupt model', () => {
    expect(actions({ kind: 'corrupt' }, true, false)).toEqual(['redownload'])
  })

  it('offers Riprova after a failure, and Annulla if bytes were kept', () => {
    const error = { kind: 'network', message: 'offline' } as const
    expect(actions({ kind: 'failed', error, bytes: 0 }, false, false)).toEqual(['retry'])
    expect(actions({ kind: 'failed', error, bytes: 5 }, false, false)).toEqual(['retry', 'cancel'])
  })

  it('offers nothing while a file is checked', () => {
    expect(actions({ kind: 'verifying' }, false, false)).toEqual([])
  })
})

describe('downloading', () => {
  it('is true while any model downloads', () => {
    expect(downloading([{ kind: 'ready' }, { kind: 'missing' }])).toBe(false)
    expect(downloading([{ kind: 'ready' }, { kind: 'downloading', bytes: 0, speed: 0 }])).toBe(true)
  })
})

describe('formatting', () => {
  it('shows the catalog sizes as #14 does', () => {
    expect(formatSize(886_381_728, 'en')).toBe('886 MB')
    expect(formatSize(63_786_048, 'it')).toBe('64 MB')
    expect(formatSize(1_234_000_000, 'it')).toBe('1,2 GB')
    expect(formatSize(2_500_000, 'en')).toBe('2.5 MB')
  })

  it('shows speeds with one decimal in the interface language', () => {
    expect(formatSpeed(12_345_678, 'it')).toBe('12,3 MB/s')
    expect(formatSpeed(12_345_678, 'en')).toBe('12.3 MB/s')
  })

  it('rounds progress down and caps it', () => {
    expect(percent(0, 100)).toBe(0)
    expect(percent(999, 1000)).toBe(99)
    expect(percent(1000, 1000)).toBe(100)
    expect(percent(5, 0)).toBe(0)
  })
})
