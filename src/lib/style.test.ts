import { describe, expect, it } from 'vitest';
// @ts-expect-error no @types/node in this project (same as vite.config.js)
import { readdirSync, readFileSync } from 'node:fs';

// Design-system guards over every stylesheet in src/: the clarity and squircle rules from the
// v2.0.0 design are easy to break with one stray value, so they are checked here.
const src = new URL('../', import.meta.url);
const svelteFiles: string[] = (readdirSync(src, { recursive: true }) as string[])
  .map((p) => p.replace(/\\/g, '/'))
  .filter((p) => p.endsWith('.svelte'));
const files: [string, string][] = [
  ['app.css', readFileSync(new URL('app.css', src), 'utf8')],
  ...svelteFiles.map((p): [string, string] => [p, readFileSync(new URL(p, src), 'utf8')]),
];
const appCss = files[0][1];

const stripComments = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, '');

/** Innermost `selector { body }` blocks, so rules inside @media are found too. */
function blocks(css: string): { selector: string; body: string }[] {
  return [...stripComments(css).matchAll(/([^{}]*)\{([^{}]*)\}/g)].map((m) => ({ selector: m[1].trim(), body: m[2] }));
}

const TOKEN_RADIUS = /^(var\(--r-[a-z0-9]+\)|var\(--radius-thumb\)|calc\(var\(--r-[a-z0-9]+\)\s*-\s*[^)]+\))$/;
const ALLOWED_RADIUS = /^(999px|50%|inherit|0)$/;

describe('style rules', () => {
  it('no font-size below 12px', () => {
    const bad: string[] = [];
    for (const [name, text] of files) {
      for (const m of text.matchAll(/font-size:\s*(\d+(\.\d+)?)px/g)) {
        if (parseFloat(m[1]) < 12) bad.push(`${name}: ${m[0]}`);
      }
    }
    expect(bad).toEqual([]);
  });

  it('radii use tokens', () => {
    const bad: string[] = [];
    for (const [name, text] of files) {
      for (const { selector, body } of blocks(text)) {
        if (selector === ':root') continue;
        for (const m of body.matchAll(/(?<![\w-])border-radius:\s*([^;]+?)\s*(;|$)/g)) {
          const v = m[1].trim();
          if (!TOKEN_RADIUS.test(v) && !ALLOWED_RADIUS.test(v)) bad.push(`${name} ${selector}: ${v}`);
        }
      }
    }
    expect(bad).toEqual([]);
  });

  it('squircle wherever a token radius is set', () => {
    const bad: string[] = [];
    for (const [name, text] of files) {
      for (const { selector, body } of blocks(text)) {
        if (/border-radius:\s*(calc\()?var\(--(r-|radius-thumb)/.test(body) && !/corner-shape:\s*squircle/.test(body)) {
          bad.push(`${name} ${selector}`);
        }
      }
    }
    expect(bad).toEqual([]);
  });

  it('muted is #a0a6b6', () => {
    expect(appCss).toMatch(/--muted:\s*#a0a6b6;/);
  });

  it('elevation tokens exist', () => {
    for (const t of ['--elev-1', '--elev-2', '--elev-3', '--elev-4', '--press-shadow']) {
      expect(appCss).toMatch(new RegExp(`${t}:\\s*[^;]+;`));
    }
  });

  it('radius scale tokens exist', () => {
    const scale = { xs: 4, sm: 9, md: 12, lg: 16, xl: 24, '2xl': 32 };
    for (const [k, px] of Object.entries(scale)) expect(appCss).toMatch(new RegExp(`--r-${k}:\\s*${px}px;`));
    expect(appCss).toMatch(/--radius-thumb:\s*var\(--r-lg\);/);
  });
});
