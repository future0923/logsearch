import { readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

export const rootDir = resolve(dirname(fileURLToPath(import.meta.url)), '..')

export function normalizedDesktopVersion(value = '0.1.0') {
  const version = String(value || '0.1.0').replace(/^v/, '')
  if (!/^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(version)) {
    throw new Error(`Invalid desktop version: ${value}`)
  }
  return version
}

export function updateTauriConfigSource(source, version) {
  const config = JSON.parse(source)
  config.version = normalizedDesktopVersion(version)
  return `${JSON.stringify(config, null, 2)}\n`
}

async function main() {
  const version = normalizedDesktopVersion(process.env.VERSION)
  const configPath = join(rootDir, 'desktop', 'src-tauri', 'tauri.conf.json')
  const source = await readFile(configPath, 'utf8')
  await writeFile(configPath, updateTauriConfigSource(source, version))
  console.log(`Desktop version set to ${version}`)
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  main().catch((error) => {
    console.error(error)
    process.exit(1)
  })
}
