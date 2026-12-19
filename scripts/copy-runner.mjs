import { copyFileSync, existsSync, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const source = resolve(root, 'src-win/target/release/src-win.exe');

if (!existsSync(source)) {
  console.error(`Runner binary not found: ${source}`);
  console.error('Run "pnpm run build:runner:win" first.');
  process.exit(1);
}

const targets = [
  resolve(root, 'src-tauri/resources/src-win.exe'),
  resolve(root, 'src-tauri/target/release/data/src-win.exe'),
];

for (const target of targets) {
  mkdirSync(dirname(target), { recursive: true });
  copyFileSync(source, target);
  console.log(`Copied runner -> ${target}`);
}
