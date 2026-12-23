// URL-safe base64 (RFC 4648 section 5, no padding) of UTF-8 text. Playground
// share links and the "Try in playground" links on the docs pages
// (docs/.vitepress/playground-links.js) both store the config this way, so
// both import it from here. Uses only TextEncoder, TextDecoder, btoa and atob,
// which browsers and Node 16+ both provide.

export function toBase64Url(text) {
  let binary = ''
  for (const byte of new TextEncoder().encode(text)) binary += String.fromCharCode(byte)
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

export function fromBase64Url(value) {
  let b64 = value.replace(/-/g, '+').replace(/_/g, '/')
  while (b64.length % 4) b64 += '='
  const binary = atob(b64)
  return new TextDecoder().decode(Uint8Array.from(binary, (c) => c.charCodeAt(0)))
}
