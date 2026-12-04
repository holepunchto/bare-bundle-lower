// `read` returns the source of the module at a URL, to place a diagnostic in.
exports.createError = function createError(diagnostics, read) {
  const [first] = diagnostics

  let message = first.message

  if (first.url) {
    const { line, column } = position(read(first.url), first.start)

    message += ` at ${first.url}:${line}:${column}`
  }

  if (diagnostics.length > 1) message += ` (and ${diagnostics.length - 1} more)`

  const err = new SyntaxError(message)
  err.diagnostics = diagnostics
  return err
}

function position(source, offset) {
  let line = 1
  let column = 1

  for (let i = 0; i < offset && i < source.byteLength; i++) {
    if (source[i] === 0x0a) {
      line++
      column = 1
    } else {
      column++
    }
  }

  return { line, column }
}
