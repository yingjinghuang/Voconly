// Release builds of this fork have their own download channel. Until that
// channel has signed updater metadata, use the Releases page for upgrades.
export const CODEX_RELEASES_URL = import.meta.env.VITE_CODEX_FORK === 'true'
  ? 'https://github.com/yingjinghuang/Voconly/releases/latest'
  : undefined;
