export type Segment = { text: string; color?: string; bold?: boolean; dim?: boolean }

// The token counts of the last main-loop request; cship ignores the other fields it carries.
export type TokenUsage = {
  input_tokens: number
  output_tokens: number
  cache_creation_input_tokens: number
  cache_read_input_tokens: number
}

declare module 'claude-code' {
  interface PluginState {
    'cship-desktop': { lines: Segment[][] | null; effort: string | null; usage: TokenUsage | null }
  }
}
