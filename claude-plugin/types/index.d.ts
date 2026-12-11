export type YapStats = { terminal: string; waits: number }

declare module 'claude-code' {
  interface PluginState {
    yap: { status: YapStats | null }
  }
}
