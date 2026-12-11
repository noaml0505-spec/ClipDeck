// Prepare a new ClipDeck release. GitHub Actions builds and publishes it.
//
//   npm run release            1.0.4 -> 1.0.5
//   npm run release -- minor   1.0.4 -> 1.1.0
//   npm run release -- major   1.0.4 -> 2.0.0
//
// Steps: bump the version everywhere, commit, and tag `v<version>`. Then push the commit and the
// tag (the script prints the exact commands); the "Release" workflow builds the signed installer
// and publishes it as a GitHub Release, which installed apps offer as "Update now".
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const root = join(import.meta.dirname, '..');
const files = {
  tauri: join(root, 'src-tauri', 'tauri.conf.json'),
  pkg: join(root, 'package.json'),
  cargo: join(root, 'src-tauri', 'Cargo.toml'),
};

const git = (...args) => spawnSync('git', args, { cwd: root, encoding: 'utf8' });
if (git('status', '--porcelain').stdout.trim()) {
  console.error('There are uncommitted changes. Commit or stash them first, then run the release.');
  process.exit(1);
}

const conf = JSON.parse(readFileSync(files.tauri, 'utf8'));
const current = conf.version;
const [maj, min, pat] = current.split('.').map(Number);
const kind = process.argv[2] ?? 'patch';
const next = { major: `${maj + 1}.0.0`, minor: `${maj}.${min + 1}.0`, patch: `${maj}.${min}.${pat + 1}` }[kind];
if (!next) {
  console.error(`Unknown bump "${kind}". Use patch, minor or major.`);
  process.exit(1);
}

writeFileSync(files.tauri, readFileSync(files.tauri, 'utf8').replace(`"version": "${current}"`, `"version": "${next}"`));
const pkg = JSON.parse(readFileSync(files.pkg, 'utf8'));
pkg.version = next;
writeFileSync(files.pkg, JSON.stringify(pkg, null, 2) + '\n');
// Only the [package] version (the first `version = ` line).
writeFileSync(files.cargo, readFileSync(files.cargo, 'utf8').replace(/^version = ".*"$/m, `version = "${next}"`));

// Keep Cargo.lock in step with the new version.
spawnSync('cargo', ['update', '--workspace', '--offline'], { cwd: join(root, 'src-tauri'), stdio: 'ignore', shell: true });

git('add', '-A');
const commit = git('commit', '-m', `release: v${next}`);
if (commit.status !== 0) {
  console.error(commit.stderr || commit.stdout);
  process.exit(1);
}
git('tag', `v${next}`);

console.log(`\nClipDeck ${current} -> ${next} (committed and tagged v${next}).\n`);
console.log('Publish it:');
console.log(`  git push origin main`);
console.log(`  git push origin v${next}\n`);
console.log('GitHub Actions then builds the installer. Installed apps offer "Update now" once the Release is out.\n');
