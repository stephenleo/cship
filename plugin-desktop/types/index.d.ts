export type Segment = { text: string; color?: string; bold?: boolean; dim?: boolean }

declare module 'claude-code' {
  interface PluginState {
    'cship-desktop': { lines: Segment[][] | null; effort: string | null }
  }
}
