// Same rules as the Rust `files::validate_name`, so the UI can explain problems before saving.
const RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;

export function nameError(name: string): string | null {
  const n = name.trim();
  if (!n) return "Name can't be empty.";
  const bad = [...n].find((c) => '<>:"/\\|?*'.includes(c) || c.charCodeAt(0) < 32);
  if (bad) return `Names can't contain ${bad}`;
  if (n.endsWith('.')) return "Names can't end with a dot.";
  if (RESERVED.test(n)) return `${n} is reserved by Windows.`;
  return null;
}
