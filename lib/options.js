const targets = new Set([
  'es5',
  'es2015',
  'es2016',
  'es2017',
  'es2018',
  'es2019',
  'es2020',
  'es2021',
  'es2022',
  'es2023',
  'es2024',
  'esnext'
])

const formats = new Set(['esm', 'cjs'])

module.exports = function resolveOptions(opts = {}) {
  const { target = 'es5', format = target === 'es5' ? 'cjs' : 'esm', jsx } = opts

  const { importSource = 'react' } = jsx || {}

  if (!targets.has(target)) throw new TypeError(`Unknown target '${target}'`)

  if (!formats.has(format)) throw new TypeError(`Unknown format '${format}'`)

  if (typeof importSource !== 'string' || importSource === '') {
    throw new TypeError('JSX import source must be a non-empty string')
  }

  if (target === 'es5' && format === 'esm') {
    throw new TypeError(`Target '${target}' does not support ES modules`)
  }

  return { target, format, importSource }
}
