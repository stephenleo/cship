import { defineConfig } from 'vitepress'
import { playgroundLinksPlugin } from './playground-links.js'

const base = '/'
const siteUrl = 'https://cship.dev'
const ogTitle = 'CShip: a beautiful, fully customizable statusline for Claude Code'
const ogDescription =
  'Starship-style TOML config, Starship module passthrough, cost, context and usage-limit thresholds, in a native Rust binary. Works with Claude Code, the Codex CLI and the Antigravity CLI.'

export default defineConfig({
  title: 'CShip',
  description: 'Beautiful, Blazing-fast, Customizable Claude Code Statusline',
  base,

  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: `${base}favicon.svg` }],
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:site_name', content: 'CShip' }],
    ['meta', { property: 'og:url', content: `${siteUrl}/` }],
    ['meta', { property: 'og:title', content: ogTitle }],
    ['meta', { property: 'og:description', content: ogDescription }],
    ['meta', { property: 'og:image', content: `${siteUrl}/og.png` }],
    ['meta', { property: 'og:image:width', content: '1280' }],
    ['meta', { property: 'og:image:height', content: '640' }],
    ['meta', { property: 'og:image:alt', content: 'CShip statusline for Claude Code' }],
    ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
    ['meta', { name: 'twitter:title', content: ogTitle }],
    ['meta', { name: 'twitter:description', content: ogDescription }],
    ['meta', { name: 'twitter:image', content: `${siteUrl}/og.png` }],
  ],

  markdown: {
    // "Try in playground" links under the TOML examples, made at build time.
    config: (md) => md.use(playgroundLinksPlugin, { base }),
  },

  vite: {
    server: {
      // The playground imports sample sessions from ../tests/fixtures.
      fs: { allow: ['..'] },
    },
  },

  themeConfig: {
    logo: { src: '/logo.png', alt: 'CShip anchor logo' },
    siteTitle: 'CShip',

    nav: [
      { text: 'Guide', link: '/' },
      { text: 'Configuration', link: '/configuration' },
      { text: 'Passthrough', link: '/passthrough' },
      { text: 'Showcase', link: '/showcase' },
      { text: 'Playground', link: '/playground' },
      { text: 'FAQ', link: '/faq' },
      { text: 'Contributing', link: '/contributing' },
      {
        text: 'GitHub',
        link: 'https://github.com/stephenleo/cship',
      },
    ],

    sidebar: [
      {
        text: 'Getting Started',
        items: [
          { text: 'Introduction', link: '/' },
          { text: 'Configuration', link: '/configuration' },
          { text: 'Playground', link: '/playground' },
        ],
      },
      {
        text: 'Advanced',
        items: [
          { text: 'Starship Passthrough', link: '/passthrough' },
          { text: 'Codex CLI', link: '/codex' },
          { text: 'Antigravity CLI', link: '/antigravity' },
        ],
      },
      {
        text: 'Community',
        items: [
          { text: 'Showcase', link: '/showcase' },
          { text: 'FAQ', link: '/faq' },
          { text: 'Contributing', link: '/contributing' },
        ],
      },
    ],

    socialLinks: [
      { icon: 'github', link: 'https://github.com/stephenleo/cship' },
    ],

    footer: {
      message: 'Released under the Apache-2.0 License.',
      copyright: 'Copyright © CShip contributors',
    },

    search: {
      provider: 'local',
    },
  },
})
