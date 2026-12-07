// Name labels: 5 characters, no vowels, no look-alikes (no 0, 1, l, i, o).
// Letters: b c d f g h j k m n p q r s t v w x z. Digits: 2 to 9.
// 19 letters then 27 characters: about 14 million names.
const LETTERS = "bcdfghjkmnpqrstvwxz";
const DIGITS = "23456789";
const ALPHABET = LETTERS + DIGITS;
export const NAME_LENGTH = 5;
export const NAME_RE = /^[bcdfghjkmnpqrstvwxz][bcdfghjkmnpqrstvwxz2-9]{4}$/;

// Unbiased pick: throw away random bytes that would favour some characters.
function pick(alphabet, randomBytes) {
  const limit = 256 - (256 % alphabet.length);
  for (;;) {
    for (const b of randomBytes(16)) if (b < limit) return alphabet[b % alphabet.length];
  }
}

export function generateLabel(randomBytes) {
  let s = pick(LETTERS, randomBytes); // first character is a letter
  for (let i = 1; i < NAME_LENGTH; i++) s += pick(ALPHABET, randomBytes);
  return s;
}

export const isValidLabel = (s) => typeof s === "string" && NAME_RE.test(s);
