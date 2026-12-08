import { describe, expect, it } from 'vitest'
import cases from '../../../tests/spec/fold.json'
import { fold } from './fold'

describe('fold', () => {
  it('folds tashkeel, tatweel, alef, yaa, taa marbuta and digits', () => {
    expect(fold('مُحَمَّد')).toBe('محمد')
    expect(fold('عـــربي')).toBe('عربي')
    expect(fold('أحمد إلى آخر ٱلكتاب')).toBe(fold('احمد الي اخر الكتاب'))
    expect(fold('مدرسة')).toBe('مدرسه')
    expect(fold('مستشفى')).toBe('مستشفي')
    expect(fold('٢٠٢٦ و ۱۲')).toBe('2026 و 12')
    expect(fold('WEB-12 Ünïcode')).toBe('web-12 ünïcode')
    expect(fold('ﻻ')).toBe('لا')
  })

  it('lowercases a capital sigma the same everywhere in a word, as the server does', () => {
    expect(fold('ΣΑΣ')).toBe('σασ')
  })

  it('folds each of the Rust rule’s cases the same way', () => {
    const wrong = (cases as [string, string][])
      .filter(([text, folded]) => fold(text) !== folded)
      .map(([text, folded]) => ({ text, expected: folded, got: fold(text) }))
    expect(wrong).toEqual([])
    expect(cases.length).toBeGreaterThan(1500)
  })
})
