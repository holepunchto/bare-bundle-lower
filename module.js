const binding = require('#binding')
const resolveOptions = require('./lib/options')
const { createError } = require('./lib/errors')

module.exports = function lowerModule(url, source, opts = {}) {
  const { target, format, importSource } = resolveOptions(opts)

  const { type = null } = opts

  url = typeof url === 'string' ? url : url.href

  const input = typeof source === 'string' ? Buffer.from(source) : source

  const result = binding.lowerModule(
    input.buffer,
    input.byteOffset,
    input.byteLength,
    target,
    format,
    importSource,
    url,
    type === null ? '' : type
  )

  if (result.diagnostics) throw createError(result.diagnostics, () => input)

  const { extension, added, required } = JSON.parse(result.meta)

  return {
    source: Buffer.from(result.buffer),
    extension,
    added,
    required
  }
}
