# bare-bundle-lower

Lower the syntax of the modules of a Bare bundle to an older ECMAScript version, such as ES5. The lowering takes a bundle and returns a new bundle, so it fits between bundling and either writing a `.bundle` file or compiling the bundle with `bare-bundle-compile`. It is meant to run at build time.

```
npm i bare-bundle-lower
```

## Usage

```js
const Bundle = require('bare-bundle')
const lower = require('bare-bundle-lower')

const bundle = new Bundle().write('/main.mjs', 'export const greet = (name) => `hello ${name}`', {
  main: true
})

lower(bundle, { target: 'es5' }).read('/main.mjs').toString()
```

Only syntax is lowered. Runtime APIs, such as `Promise`, `Symbol`, and `WeakMap`, are not polyfilled and must be provided by the target engine. The helpers that lowered syntax relies on are inlined into each module that uses them.

Modules are produced in one of two formats, set with `format`. With `esm`, the default for every target but `es5`, ES modules stay ES modules. With `cjs`, the default and only option for `es5`, the bundle loads without ES module support, which suits engines that support modern syntax but no ES modules, such as `JavaScriptCore.framework`. For example, `{ target: 'esnext', format: 'cjs' }` converts module syntax and nothing else.

With `cjs`, ES modules are converted to CommonJS and `import()` is converted to `require()` in every module, including CommonJS modules. Lowered modules are recorded with type `script`, and the imports converted to `require()` resolve with the `require` condition in place of the `import` condition. Import attributes are passed on to `require()`. As in Bare, the default export of a CommonJS module is its `exports.default` if it has one and its whole `exports` otherwise, regardless of `__esModule`. The `import.meta` properties of converted modules are rewritten to their CommonJS equivalents: `url` to `module.url.href`, `main` to `require.main === module`, `cache` to `require.cache`, `dirname` to `__dirname`, `filename` to `__filename`, `resolve()` to `require.resolve()`, `addon()` to `require.addon()`, and `asset()` to `require.asset()`. Top-level `await` cannot be converted and is reported as an error. A CommonJS module shares the resolutions of its own `require()` calls with its converted `import()` calls, so an `import()` of a specifier that the module resolves to a different module for `require()` cannot be converted either and is reported as an error.

JSX is lowered too, with the automatic runtime of React. A module that uses JSX imports `jsx()`, `jsxs()` and `Fragment` from `react/jsx-runtime`, or from `${importSource}/jsx-runtime` with `{ jsx: { importSource } }`. A module can also name its own import source with a `@jsxImportSource` comment. The import is added after bundling, so the bundle has no resolution for it from that module. The module resolves it as the other modules of the bundle do, so another module must import the runtime, such as the entry point of the application. A bundle that resolves it to different modules, or not at all, is reported as an error.

```js
const bundle = new Bundle()
  .write('/main.js', "require('react/jsx-runtime')\nrequire('./app.js')", {
    main: true,
    imports: { 'react/jsx-runtime': '/node_modules/react/jsx-runtime.js', './app.js': '/app.js' }
  })
  .write('/app.js', 'module.exports = <Text>Hello</Text>')

lower(bundle, { target: 'esnext', format: 'cjs' })
```

### Single modules

`bare-bundle-lower/module` lowers one module at a time, before there is a bundle. It takes the URL and source of the module and the same options, and `type` in place of the type a bundle header records:

```js
const lowerModule = require('bare-bundle-lower/module')

const { source, extension, added, required } = lowerModule(
  'file:///app/app.jsx',
  'module.exports = <Text>Hello</Text>',
  { target: 'esnext', format: 'cjs' }
)
```

Nothing is resolved, so the result reports what the caller has to resolve itself. `added` lists the specifiers that lowering added, such as `react/jsx-runtime`. `required` lists the specifiers that now resolve with the `require` condition: every import of an ES module converted to CommonJS, and every converted `import()`. `extension` is the extension to store the module with: `.cjs` for an ES module converted to CommonJS, `.js` for any other `.jsx` module, and the extension of the URL otherwise. A module that a bundle would leave untouched is returned as it is.

## License

Apache-2.0
