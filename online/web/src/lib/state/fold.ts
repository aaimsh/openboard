// Search folding, as the server folds (ob_shared::fold): matching ignores case, Arabic marks and
// letter forms, and the digit script. Checked against the Rust rule on every letter of the
// scripts people write in (tests/spec/fold.json).

/** Tashkeel and Quranic marks, superscript alef, tatweel. */
const MARKS = /[\u064b-\u065f\u0670\u06d6-\u06ed\u0640]/g
/** آ أ إ ٱ */
const ALEFS = /[\u0622\u0623\u0625\u0671]/g
const ARABIC_INDIC_DIGITS = /[\u0660-\u0669]/g
const PERSIAN_DIGITS = /[\u06f0-\u06f9]/g

export function fold(text: string): string {
  let s = text.normalize('NFKC')
  // Rust lowercases each character on its own, so a capital sigma is σ even at a word's end,
  // where JavaScript's toLowerCase writes ς. No other mapping depends on its neighbours.
  if (s.includes('Σ')) s = s.replaceAll('Σ', 'σ')
  return s
    .toLowerCase()
    .replace(MARKS, '')
    .replace(ALEFS, 'ا')
    .replaceAll('ى', 'ي')
    .replaceAll('ة', 'ه')
    .replace(ARABIC_INDIC_DIGITS, (d) => String.fromCharCode(d.charCodeAt(0) - 0x0660 + 0x30))
    .replace(PERSIAN_DIGITS, (d) => String.fromCharCode(d.charCodeAt(0) - 0x06f0 + 0x30))
}
