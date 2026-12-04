const Bundle = require('bare-bundle')
const binding = require('#binding')
const resolveOptions = require('./lib/options')
const { createError } = require('./lib/errors')

module.exports = function lower(bundle, opts = {}) {
  const { target, format, importSource } = resolveOptions(opts)

  if (!Bundle.isBundle(bundle)) bundle = Bundle.from(bundle)

  const input = bundle.toBuffer()

  const result = binding.lower(
    input.buffer,
    input.byteOffset,
    input.byteLength,
    target,
    format,
    importSource
  )

  if (result.diagnostics) {
    throw createError(result.diagnostics, (url) => bundle.read(url))
  }

  return Bundle.from(Buffer.from(result.buffer))
}
