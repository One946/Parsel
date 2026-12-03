// The vocabulary becomes Whisper's initial prompt, of which the model keeps
// about 224 tokens (half its 448-token text context). The window counts them
// without the model: Whisper's byte-level BPE averages about 4 bytes of text
// per token on words, with a token for most punctuation marks.

export const MAX_TOKENS = 224

const PIECES = /\s*[\p{L}\p{N}]+|\s*[^\s\p{L}\p{N}]/gu

/** An estimate of the vocabulary's length in Whisper tokens. */
export function estimateTokens(text: string): number {
  const encoder = new TextEncoder()
  let tokens = 0
  for (const [piece] of text.matchAll(PIECES)) {
    // A leading space is part of the word's token, as in GPT-2's BPE.
    const bytes = encoder.encode(piece.trimStart()).length
    tokens += Math.max(1, Math.ceil(bytes / 4))
  }
  return tokens
}
