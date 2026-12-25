#!/usr/bin/env node
// npm create @dockista/desktop my-app
import { cpSync, existsSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs'
import { basename, join, relative, resolve } from 'node:path'

const folder = process.argv[2]
if (!folder || folder.startsWith('-')) {
  console.error('Give the folder for your app:\n\n  npm create @dockista/desktop my-app')
  process.exit(1)
}
const target = resolve(folder)
if (existsSync(target) && readdirSync(target).length > 0) {
  console.error(`${target} is not empty.`)
  process.exit(1)
}

// One name for the npm package, the Rust package and the program, so only what all of them accept.
const name = basename(target).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^[-0-9]+|-+$/g, '') || 'my-app'
const title = name.replace(/(^|-)([a-z0-9])/g, (_, before, letter) => (before && ' ') + letter.toUpperCase())

cpSync(join(import.meta.dirname, 'template'), target, { recursive: true })
renameSync(join(target, '_gitignore'), join(target, '.gitignore')) // npm leaves out a real one
// Cargo looks at every Cargo.toml in a git repository it uses, and would stumble over the placeholders.
renameSync(join(target, 'src-tauri/_Cargo.toml'), join(target, 'src-tauri/Cargo.toml'))
for (const file of ['package.json', 'index.html', 'README.md', 'AGENTS.md', 'src-tauri/Cargo.toml', 'src-tauri/tauri.conf.json']) {
  const path = join(target, file)
  writeFileSync(path, readFileSync(path, 'utf8').replaceAll('{{name}}', name).replaceAll('{{title}}', title))
}

console.log(`
${title} is ready. Next:

  cd ${relative(process.cwd(), target) || '.'}
  npm install
  npm start

The first start builds Tauri and takes some minutes. It needs Rust: https://rustup.rs
`)
