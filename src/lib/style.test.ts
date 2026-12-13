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

// ---- font size ------------------------------------------------------------------------------

/** `font-size:` and the `font:` shorthand (not `--font:` or `font-weight:` etc). */
const FONT_DECL = /(?<![\w-])font(-size)?:\s*([^;}"'\n]+)/g;
const LENGTH = /(?<![\w.-])(\d*\.?\d+)(px|rem|em|pt)\b/;
const MIN = { px: 12, rem: 0.75, em: 0.75, pt: 9 } as const;

function fontViolations(name: string, text: string): string[] {
  const bad: string[] = [];
  for (const m of stripComments(text).matchAll(FONT_DECL)) {
    const value = m[2].trim();
    // In the shorthand the size is the first length (an optional `/line-height` follows it).
    const len = value.match(LENGTH);
    if (/calc\(|clamp\(|min\(|max\(/.test(value) && /font-size/.test(m[0])) bad.push(`${name}: ${m[0].trim()} (computed size)`);
    else if (len && parseFloat(len[1]) < MIN[len[2] as keyof typeof MIN]) bad.push(`${name}: ${m[0].trim()}`);
  }
  return bad;
}

// ---- radius ---------------------------------------------------------------------------------

/** `border-radius` and every longhand (physical and logical), with or without `-webkit-`. */
const RADIUS_DECL =
  /(?<![\w-])(?:-webkit-)?border(?:-(?:top|bottom)-(?:left|right)|-(?:start|end)-(?:start|end))?-radius:\s*([^;}]+?)\s*(?=;|}|$)/g;
const TOKEN_RADIUS = /^(var\(--r-[a-z0-9]+\)|var\(--radius-thumb\)|calc\(var\(--r-[a-z0-9]+\)\s*-\s*[^)]+\))$/;
const ALLOWED_RADIUS = /^(999px|50%|inherit|0)$/;

function radiusViolations(name: string, text: string): string[] {
  const bad: string[] = [];
  for (const { selector, body } of blocks(text)) {
    if (selector === ':root') continue;
    for (const m of body.matchAll(RADIUS_DECL)) {
      const v = m[1].trim();
      if (!TOKEN_RADIUS.test(v) && !ALLOWED_RADIUS.test(v)) bad.push(`${name} ${selector}: ${m[0].trim()}`);
    }
  }
  return bad;
}

function squircleViolations(name: string, text: string): string[] {
  const bad: string[] = [];
  for (const { selector, body } of blocks(text)) {
    const usesToken = [...body.matchAll(RADIUS_DECL)].some((m) => TOKEN_RADIUS.test(m[1].trim()));
    if (usesToken && !/corner-shape:\s*squircle/.test(body)) bad.push(`${name} ${selector}`);
  }
  return bad;
}

// ---- the guards checked against bad input, so a weak regex cannot pass silently --------------

describe('style checker', () => {
  it('flags small fonts in every form', () => {
    for (const css of [
      'a { font-size: 11px; }',
      'a { font-size: .5px; }',
      'a { font-size: 11.5px }',
      'a { font: 600 11px var(--font); }',
      'a { font: 10px/1.4 var(--font); }',
      'a { font-size: 0.7rem; }',
      'a { font-size: .6em; }',
      'a { font: italic 0.5rem serif; }',
      'a { font-size: 8pt; }',
      'a { font-size: calc(1px + 1px); }',
    ]) {
      expect(fontViolations('t', css), css).toHaveLength(1);
    }
  });

  it('passes fonts at or above 12px and non-size declarations', () => {
    for (const css of [
      'a { font-size: 12px; }',
      'a { font: 600 16px var(--font-display); }',
      'a { font: 14px/1.45 var(--font); }',
      'a { font: inherit; }',
      'a { font-size: 0.75rem; font-weight: 600; font-variant-numeric: tabular-nums; }',
      ':root { --font: "Segoe UI"; --font-size-x: 4px; }',
    ]) {
      expect(fontViolations('t', css), css).toEqual([]);
    }
  });

  it('flags raw radii in shorthand, longhands, logical and prefixed forms', () => {
    for (const css of [
      'a { border-radius: 8px; }',
      'a { border-radius: 4px 4px 0 0; }',
      'a { border-top-left-radius: 8px; }',
      'a { border-bottom-right-radius: 3px }',
      'a { border-start-start-radius: 6px; }',
      'a { border-end-start-radius: 6px; }',
      'a { -webkit-border-radius: 6px; }',
      '@media (x) { a { border-radius: 10px; } }',
    ]) {
      expect(radiusViolations('t', css), css).toHaveLength(1);
    }
  });

  it('passes tokens, capsules, circles and the root scale', () => {
    for (const css of [
      'a { border-radius: var(--r-md); }',
      'a { border-top-left-radius: var(--r-sm); }',
      'a { border-radius: calc(var(--r-lg) - 4px); }',
      'a { border-radius: 999px; } b { border-radius: 50%; } c { border-radius: inherit; } d { border-radius: 0; }',
      ':root { --r-xs: 4px; }',
    ]) {
      expect(radiusViolations('t', css), css).toEqual([]);
    }
  });

  it('flags a token radius without squircle, in any radius property', () => {
    expect(squircleViolations('t', 'a { border-radius: var(--r-md); }')).toHaveLength(1);
    expect(squircleViolations('t', 'a { border-start-end-radius: var(--r-md); }')).toHaveLength(1);
    expect(squircleViolations('t', 'a { -webkit-border-radius: var(--radius-thumb); }')).toHaveLength(1);
    expect(squircleViolations('t', 'a { border-radius: var(--r-md); corner-shape: squircle; }')).toEqual([]);
    expect(squircleViolations('t', 'a { border-radius: 999px; }')).toEqual([]);
  });
});

// ---- the rules, over the real sources --------------------------------------------------------

describe('style rules', () => {
  it('no font-size below 12px', () => {
    expect(files.flatMap(([n, t]) => fontViolations(n, t))).toEqual([]);
  });

  it('radii use tokens', () => {
    expect(files.flatMap(([n, t]) => radiusViolations(n, t))).toEqual([]);
  });

  it('squircle wherever a token radius is set', () => {
    expect(files.flatMap(([n, t]) => squircleViolations(n, t))).toEqual([]);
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
