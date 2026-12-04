import Buffer from 'bare-buffer'
import { type LowerDiagnostic, type LowerOptions } from '.'

interface LowerModuleOptions extends LowerOptions {
  /**
   * The type of the module, as a bundle header would record it. Defaults to the type its extension
   * implies.
   */
  type?: string | null
}

interface LowerModuleResult {
  /** The lowered source, or the source as it was for a module that is not lowered. */
  source: Buffer
  /**
   * The extension to store the module with: `.js` for a lowered `.jsx` module, `.cjs` for an ES
   * module converted to CommonJS, and the extension of `url` otherwise.
   */
  extension: string
  /** The specifiers that lowering added, such as `react/jsx-runtime` for a module with JSX. */
  added: string[]
  /** The specifiers that now resolve with the `require` condition in place of `import`. */
  required: string[]
}

/**
 * Lower the syntax of the module at `url` with `source`, as `lower()` lowers a module of a bundle.
 * A module that a bundle would leave untouched is returned as it is. Unlike `lower()`, nothing is
 * resolved, so the specifiers that lowering adds or converts are reported for the caller to
 * resolve.
 * @throws {SyntaxError} the module cannot be parsed or lowered. The error has a `diagnostics`
 * property listing every problem found.
 */
declare function lowerModule(
  url: URL | string,
  source: Buffer | Uint8Array | string,
  opts?: LowerModuleOptions
): LowerModuleResult

declare namespace lowerModule {
  export { type LowerModuleOptions, type LowerModuleResult, type LowerDiagnostic }
}

export = lowerModule
