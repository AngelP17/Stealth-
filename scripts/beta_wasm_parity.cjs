#!/usr/bin/env node
'use strict'

const assert = require('node:assert/strict')
const {spawnSync} = require('node:child_process')
const {mkdtempSync, readFileSync, rmSync, writeFileSync} = require('node:fs')
const {tmpdir} = require('node:os')
const {join, resolve} = require('node:path')

const ROOT = resolve(__dirname, '..')
const TARGET = join(ROOT, 'target', 'stealth-beta-parity')
const MAX_BUILD_MS = 10 * 60 * 1000

// Synthetic 24x16 gradients encoded as PNG. The second fixture contains alpha.
const opaque = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAABgAAAAQCAIAAACDRijCAAAAIklEQVR4nGNkYGDgZGClHLEw8LIyMFABjRo0atCoQSPVIADe4AlL4m//pwAAAABJRU5ErkJggg==', 'base64')
const transparent = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAABgAAAAQCAYAAAAMJL+VAAAAKUlEQVR4nGNkYGAQ4WRgZaUVZmHgZWVlYKAdHrVg1IJRC0YtGLWAGhgAd3EQ2hsPdFQAAAAASUVORK5CYII=', 'base64')

function build(command, args) {
  const run = spawnSync(command, args, {
    cwd: ROOT,
    stdio: ['ignore', 2, 2],
    timeout: MAX_BUILD_MS,
  })
  if (run.error) throw run.error
  assert.equal(run.status, 0, [command, ...args].join(' '))
}

function loadAdapter(work) {
  const triple = 'wasm32-unknown-unknown'
  build('cargo', ['build', '--release', '--locked', '-p', 'stealth-cli', '--target-dir', TARGET])
  build('cargo', [
    'build', '--release', '--locked', '--manifest-path', 'web/wasm/Cargo.toml',
    '--target', triple, '--target-dir', TARGET,
  ])
  build('wasm-bindgen', [
    join(TARGET, triple, 'release', 'stealth_web.wasm'),
    '--target', 'nodejs', '--out-dir', work, '--out-name', 'stealth',
  ])
  return require(join(work, 'stealth.js'))
}

function nativeResult(input, target, format, output) {
  const name = process.platform === 'win32' ? 'stealth.exe' : 'stealth'
  const base = format === 'png-palette' ? 'png' : format === 'webp-lossy' ? 'webp' : format
  const flags = format === 'png-palette' ? ['--palette-colors', '128'] : format === 'webp-lossy' ? ['--lossy-webp'] : []
  const run = spawnSync(
    join(TARGET, 'release', name),
    [input, '--target-size', String(target), '--format', base, '--out-dir', output, '--json', ...flags],
    {encoding: 'utf8', timeout: 15_000},
  )
  if (run.error) throw run.error
  assert.ok(run.status === 0 || run.status === 1, run.stderr)
  const row = JSON.parse(run.stdout)
  if (run.status === 1) {
    assert.equal(row.status, 'error')
    return {error: row.error}
  }
  assert.equal(row.status, 'ok')
  return {bytes: readFileSync(row.output), report: row.report}
}

function wasmResult(adapter, input, target, format) {
  let result
  try {
    result = adapter.compress_image(input, target, format, 40, false, false)
  } catch (error) {
    return {error: String(error)}
  }
  try {
    return {bytes: Buffer.from(result.take_bytes()), report: JSON.parse(result.report_json())}
  } finally {
    result.free()
  }
}

function verifyOutput({bytes, report}, input, target, format) {
  assert.ok(bytes.length > 0 && bytes.length <= target)
  assert.equal(report.input_bytes, input.length)
  assert.equal(report.output_bytes, bytes.length)
  assert.equal(report.target_bytes, target)
  const base = format === 'png-palette' ? 'png' : format === 'webp-lossy' ? 'webp' : format
  assert.equal(report.format, base)
  if (format === 'png-palette') {
    assert.equal(report.palette_color_limit, 128)
    assert.equal(bytes[25], 3)
  }
  if (format === 'webp-lossy') {
    assert.equal(report.webp_lossy, true)
    assert.ok(bytes.includes(Buffer.from('VP8 ')))
  }
  assert.equal(report.original_width, 24)
  assert.equal(report.original_height, 16)
  assert.equal(report.width, 24)
  assert.equal(report.height, 16)
  assert.equal(report.resized, false)
  assert.equal(report.flattened_alpha, false)
  const signature = {
    jpeg: () => bytes.subarray(0, 2).toString('hex') === 'ffd8',
    png: () => bytes.subarray(0, 8).toString('hex') === '89504e470d0a1a0a',
    webp: () => bytes.toString('ascii', 0, 4) === 'RIFF' && bytes.toString('ascii', 8, 12) === 'WEBP',
  }
  assert.ok(signature[base](), 'output signature does not match its declared format')
}

function main() {
  const work = mkdtempSync(join(tmpdir(), 'stealth-beta-parity-'))
  const cases = [
    {name: 'jpeg-opaque', input: opaque, target: 8192, format: 'jpeg'},
    {name: 'png-transparent', input: transparent, target: 8192, format: 'png'},
    {name: 'webp-transparent', input: transparent, target: 8192, format: 'webp'},
    {name: 'indexed-png', input: transparent, target: 8192, format: 'png-palette'},
    {name: 'lossy-webp', input: transparent, target: 8192, format: 'webp-lossy'},
    {name: 'indexed-unreachable', input: opaque, target: 1, format: 'png-palette', failure: /infeasible/},
    {name: 'lossy-webp-unreachable', input: opaque, target: 1, format: 'webp-lossy', failure: /infeasible/},
    {name: 'jpeg-refuses-alpha', input: transparent, target: 8192, format: 'jpeg', failure: /transparency/},
    {name: 'png-unreachable', input: opaque, target: 1, format: 'png', failure: /infeasible/},
  ]
  const checks = []
  const finish = status => console.log(JSON.stringify({
    schema_version: 1,
    scope: 'native-wasm-adapter-parity',
    status,
    checks,
  }))
  try {
    const adapter = loadAdapter(work)
    for (const {name, input, target, format, failure} of cases) {
      try {
        const source = join(work, name + '.png')
        writeFileSync(source, input)
        const cli = nativeResult(source, target, format, join(work, name))
        const wasm = wasmResult(adapter, input, target, format)
        if (failure) {
          assert.match(cli.error, failure)
          assert.match(wasm.error, failure)
        } else {
          verifyOutput(cli, input, target, format)
          verifyOutput(wasm, input, target, format)
        }
        checks.push({name, status: 'pass'})
      } catch (error) {
        checks.push({name, status: 'fail', detail: error.message})
      }
    }
  } catch (error) {
    checks.push({name: 'build', status: 'error', detail: error.message})
  } finally {
    rmSync(work, {force: true, recursive: true})
  }
  const passed = checks.every(check => check.status === 'pass')
  finish(passed ? 'pass' : 'fail')
  return passed ? 0 : 1
}

process.exitCode = main()
