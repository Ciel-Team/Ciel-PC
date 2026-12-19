// Phase 0 trial: can a Rust Ciel install itself over an Electron one, silently, the way
// today's app updates itself?
//
//     cargo build --release -p trial-look
//     npm install && npm start        (in this folder, on Windows)
//
// It uses its own name, app ID and temporary folder, never the real Ciel's, and removes
// everything at the end. The "old" app is a stand-in laid out like Electron's folder.

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const NAME = 'Ciel Update Trial';
const APP_ID = 'app.ciel.haze.trial';
/** The ID Windows knows today's Ciel by, read from a PC with Ciel 2.0.3 installed. */
const CIEL_WINDOWS_ID = '37b642f4-9340-5017-9e46-979df0ac84c7';

const here = path.dirname(fileURLToPath(import.meta.url));
const rustApp = path.join(here, '../../target/release/trial-look.exe');
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'ciel-update-'));
const installed = path.join(work, 'installed');
const exe = path.join(installed, `${NAME}.exe`);

let failed = false;
function check(what, passed, detail = '') {
  failed ||= !passed;
  console.log(`${passed ? 'PASS' : 'FAIL'}  ${what}${detail && `  (${detail})`}`);
}

/** electron-builder's rule: a version 5 UUID of the app ID. */
function windowsId(appId) {
  const space = Buffer.from('50e065bc313411e69bab38c9862bdaf3', 'hex');
  const hash = createHash('sha1').update(space).update(appId).digest().subarray(0, 16);
  hash[6] = (hash[6] & 0x0f) | 0x50;
  hash[8] = (hash[8] & 0x3f) | 0x80;
  return hash.toString('hex').replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5');
}

const powershell = (script) =>
  execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();

/** The process ids running from the trial's own folder, and no others. */
const running = () =>
  powershell(`Get-CimInstance Win32_Process | Where-Object ExecutablePath -eq '${exe}' | ForEach-Object ProcessId`)
    .split(/\s+/).filter(Boolean).map(Number);

const listed = () =>
  powershell(`Get-ChildItem HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall | Get-ItemProperty | Where-Object DisplayName -like '${NAME}*' | ForEach-Object { $_.PSChildName + ' ' + $_.DisplayVersion }`)
    .split(/\r?\n/).filter(Boolean);

async function until(condition, seconds = 30) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; ) {
    if (condition()) return true;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  return condition();
}

function makeInstaller(version, files) {
  const app = path.join(work, `app-${version}`);
  for (const [name, content] of Object.entries({ [`${NAME}.exe`]: rustApp, ...files })) {
    fs.mkdirSync(path.dirname(path.join(app, name)), { recursive: true });
    if (content === rustApp) fs.copyFileSync(rustApp, path.join(app, name));
    else fs.writeFileSync(path.join(app, name), content);
  }
  // The same installer settings as today's desktop/electron-builder.yml, minus the
  // desktop shortcut and the ciel:// links, which belong to the real app.
  const project = path.join(work, `project-${version}`);
  fs.mkdirSync(project);
  fs.writeFileSync(path.join(project, 'package.json'), JSON.stringify({
    name: 'ciel-update-trial', version, description: NAME, author: 'haze',
  }));
  const config = path.join(project, 'installer.json');
  fs.writeFileSync(config, JSON.stringify({
    appId: APP_ID,
    productName: NAME,
    electronVersion: '45.5.0',
    artifactName: 'Setup-${version}.${ext}',
    directories: { output: work },
    win: { target: 'nsis' },
    nsis: {
      oneClick: false, perMachine: false, allowToChangeInstallationDirectory: true,
      createDesktopShortcut: false, differentialPackage: false,
    },
  }));
  const built = spawnSync(process.execPath, [
    path.join(here, 'node_modules/electron-builder/cli.js'),
    '--win', '--x64', '--prepackaged', app, '--projectDir', project, '--config', config, '--publish', 'never',
  ], { encoding: 'utf8' });
  if (built.status !== 0) throw new Error(`the installer wasn't built:\n${built.stdout}\n${built.stderr}`);
  return path.join(work, `Setup-${version}.exe`);
}

try {
  check('the real app ID gives the ID Windows knows Ciel by', windowsId('app.ciel.haze') === CIEL_WINDOWS_ID);

  const before = makeInstaller('2.0.5', {
    'ffmpeg.dll': 'old', 'icudtl.dat': 'old', 'resources.pak': 'old',
    'locales/en-US.pak': 'old', 'resources/app.asar': 'old',
  });
  // electron-builder fails on an app without a resources folder, so the Rust one has it too.
  const after = makeInstaller('3.0.0', { 'resources/LICENSE.txt': 'new' });
  console.log(`      the new installer is ${(fs.statSync(after).size / 1e6).toFixed(1)} MB`);

  // The user's data lives apart from the app, as it does today.
  const data = path.join(work, 'data.json');
  fs.writeFileSync(data, '{"liked":["a song"]}');

  execFileSync(before, ['/S', `/D=${installed}`], { windowsVerbatimArguments: true });
  check('the old app installs', fs.existsSync(path.join(installed, 'resources/app.asar')));
  check('Windows lists it once', listed().length === 1, listed().join(', '));
  const id = listed()[0]?.split(' ')[0];

  // As today's updater does it: the open app starts the installer, then closes itself.
  // (The installer alone would leave a running copy open next to the new one.)
  spawn(exe, { detached: true, stdio: 'ignore' }).unref();
  check('the old app is open', await until(() => running().length === 1));
  const [oldProcess] = running();
  const installer = spawn(after, ['--updated', '/S', '--force-run'], { stdio: 'ignore' });
  const finished = new Promise((resolve) => installer.once('exit', resolve));
  process.kill(oldProcess);
  check('the new installer finishes', (await finished) === 0);

  check('the new app is in the same folder', fs.existsSync(path.join(installed, 'resources/LICENSE.txt')));
  check('nothing of the old app is left',
    !['ffmpeg.dll', 'icudtl.dat', 'resources.pak', 'locales', 'resources/app.asar']
      .some((name) => fs.existsSync(path.join(installed, name))));
  check('Windows still lists it once, under the same ID, as 3.0.0',
    listed().length === 1 && listed()[0] === `${id} 3.0.0`, listed().join(', '));
  check('the new app opened by itself',
    await until(() => running().length === 1 && running()[0] !== oldProcess));
  check('the data is untouched', fs.readFileSync(data, 'utf8') === '{"liked":["a song"]}');
} finally {
  if (fs.existsSync(exe)) {
    for (const process_ of running()) process.kill(process_);
    await until(() => running().length === 0);
    execFileSync(path.join(installed, `Uninstall ${NAME}.exe`), ['/currentuser', '/S']);
    check('it uninstalls cleanly', await until(() => !fs.existsSync(exe) && listed().length === 0));
  }
  // The installer keeps a copy of itself here for later updates.
  fs.rmSync(path.join(process.env.LOCALAPPDATA, 'ciel-update-trial-updater'), { recursive: true, force: true });
  fs.rmSync(work, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
}
process.exitCode = failed ? 1 : 0;
