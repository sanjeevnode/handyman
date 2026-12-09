// Writes a version, such as 0.2.1, into every file that holds the app's version:
// app/tauri.conf.json (what the installer and the app show), the Cargo workspace and
// ui/package.json. CI runs it before building a release; nothing is committed.
//
//   node scripts/set-version.mjs 0.2.1
import { readFileSync, writeFileSync } from 'node:fs';

const version = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(version ?? '')) {
  console.error('Give a version like 1.2.3.');
  process.exit(1);
}

function edit(path, change) {
  const before = readFileSync(path, 'utf8');
  const after = change(before);
  if (after === before && !before.includes(version)) {
    console.error(`Couldn't find the version in ${path}.`);
    process.exit(1);
  }
  writeFileSync(path, after);
}

const json = (text) => text.replace(/("version":\s*)"[^"]*"/, `$1"${version}"`);
edit('app/tauri.conf.json', json);
edit('ui/package.json', json);
// The first `version = "..."` in Cargo.toml is the one under [workspace.package].
edit('Cargo.toml', (text) => text.replace(/^version = "[^"]*"/m, `version = "${version}"`));
console.log(`Version set to ${version}.`);
