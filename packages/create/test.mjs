// Creates an app from the template with the packages of this repository, and checks that it compiles.
// With --rust also its Rust side. The app stays in the folder that is printed, to try it.
import { execSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const root = join(import.meta.dirname, '../..')
const folder = mkdtempSync(join(tmpdir(), 'dockista-'))
const app = join(folder, 'My new-app 2')
const run = (command, cwd) => execSync(command, { cwd, stdio: 'inherit' })

run(`pnpm pack --config.ignore-scripts=true --pack-destination "${folder}"`, join(root, 'packages/desktop'))
run(`node "${join(import.meta.dirname, 'index.js')}" "${app}"`, folder)
const manifest = join(app, 'package.json')
const packed = readdirSync(folder).find((file) => file.endsWith('.tgz'))
const json = JSON.parse(readFileSync(manifest, 'utf8'))
if (json.name !== 'my-new-app-2') throw new Error(`the name became ${json.name}`)
json.dependencies['@dockista/desktop'] = `file:../${packed}`
writeFileSync(manifest, JSON.stringify(json, null, 2))

run('npm install --no-audit --no-fund', app)
run('npm run web:build', app)
if (process.argv.includes('--rust')) {
  // Until it is on crates.io, and to check the version that is here.
  const cargo = join(app, 'src-tauri/.cargo')
  const plugin = join(root, 'crates/tauri-plugin-dockista').replaceAll('\\', '/')
  mkdirSync(cargo)
  writeFileSync(join(cargo, 'config.toml'), `[patch.crates-io]\ntauri-plugin-dockista = { path = "${plugin}" }\n`)
  run('cargo check', join(app, 'src-tauri'))
}
console.log(`ok, the app is in ${app}`)
