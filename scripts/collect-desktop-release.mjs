import { cp, mkdir, readdir, rm } from 'node:fs/promises'
import { dirname, extname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

export const rootDir = resolve(dirname(fileURLToPath(import.meta.url)), '..')

const desktopName = 'log-search-desktop'
const version = (process.env.VERSION || '0.1.0').replace(/^v/, '')
const packageSuffix = process.env.RELEASE_PACKAGE_SUFFIX || `${process.platform}_${process.arch}`
const platform = process.env.RELEASE_PLATFORM || process.platform
const rustTarget = process.env.RELEASE_RUST_TARGET || ''
const distDir = join(rootDir, 'dist')

const desiredExtensionsByPlatform = {
  windows: ['.exe'],
  macos: ['.dmg'],
  linux: ['.AppImage', '.deb'],
}

function desiredExtensions(value = platform) {
  return desiredExtensionsByPlatform[value] ?? []
}

export function desktopAssetName({ version: value, packageSuffix: suffix, extension }) {
  return `${desktopName}_${value}_${suffix}${extension}`
}

async function walk(dir) {
  const entries = await readdir(dir, { withFileTypes: true })
  const files = []
  for (const entry of entries) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) {
      files.push(...await walk(path))
    } else {
      files.push(path)
    }
  }
  return files
}

function artifactRoots() {
  const roots = []
  if (rustTarget) roots.push(join(rootDir, 'target', rustTarget, 'release', 'bundle'))
  roots.push(join(rootDir, 'target', 'release', 'bundle'))
  return roots
}

export async function collectDesktopRelease({
  version: value = version,
  packageSuffix: suffix = packageSuffix,
  platform: targetPlatform = platform,
  rustTarget: target = rustTarget,
  outputDir = distDir,
} = {}) {
  const extensions = desiredExtensions(targetPlatform)
  if (!extensions.length) {
    throw new Error(`Unsupported desktop release platform: ${targetPlatform}`)
  }

  const roots = target
    ? [join(rootDir, 'target', target, 'release', 'bundle'), join(rootDir, 'target', 'release', 'bundle')]
    : artifactRoots()
  const found = []

  for (const root of roots) {
    try {
      const files = await walk(root)
      found.push(...files.filter((file) => extensions.includes(extname(file))))
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
    }
  }

  if (!found.length) {
    throw new Error(`No desktop bundles found for ${targetPlatform}; checked ${roots.join(', ')}`)
  }

  await mkdir(outputDir, { recursive: true })
  const copied = []
  for (const source of found) {
    const extension = extname(source)
    const targetPath = join(outputDir, desktopAssetName({
      version: value,
      packageSuffix: suffix,
      extension,
    }))
    await rm(targetPath, { force: true })
    await cp(source, targetPath)
    copied.push(targetPath)
  }
  return copied
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  collectDesktopRelease().then((files) => {
    for (const file of files) console.log(file)
  }).catch((error) => {
    console.error(error)
    process.exit(1)
  })
}
