export type Segment = { text: string; color?: string; bold?: boolean; dim?: boolean }

// The last main-loop request's tokens, as the status line's context_window.current_usage has them.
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
