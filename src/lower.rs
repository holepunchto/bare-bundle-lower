use swc_core::common::comments::SingleThreadedComments;
use swc_core::common::sync::Lrc;
use swc_core::common::{FileName, GLOBALS, Globals, Mark, SourceMap, Span, Spanned};
use swc_core::ecma::ast::{
    CallExpr, Callee, EsVersion, ExportAll, Expr, ImportDecl, JSXElement, JSXFragment, Lit,
    NamedExport, Program,
};
use swc_core::ecma::codegen::{Config, Emitter, text_writer::JsWriter};
use swc_core::ecma::parser::{EsSyntax, Parser, StringInput, Syntax};
use swc_core::ecma::preset_env::transform_from_es_version;
use swc_core::ecma::transforms::base::helpers::{HELPERS, Helpers, inject_helpers};
use swc_core::ecma::transforms::base::{
    assumptions::Assumptions, fixer::fixer, hygiene::hygiene, resolver,
};
use swc_core::ecma::transforms::module::common_js::{self, FeatureFlag};
use swc_core::ecma::transforms::module::path::Resolver;
use swc_core::ecma::transforms::module::util::ImportInterop;
use swc_core::ecma::transforms::react::{self, Runtime};
use swc_core::ecma::visit::{Visit, VisitWith};

use crate::bundle::{Bundle, Data};
use crate::commonjs;

pub struct Options {
    pub target: EsVersion,
    pub format: Format,
    pub jsx_import_source: String,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Esm,
    Cjs,
}

pub struct Diagnostic {
    pub url: String,
    pub start: u32,
    pub end: u32,
    pub message: String,
}

impl Diagnostic {
    pub fn new(url: &str, message: impl Into<String>) -> Self {
        Diagnostic {
            url: url.into(),
            start: 0,
            end: 0,
            message: message.into(),
        }
    }
}

pub fn parse_target(target: &str) -> Option<EsVersion> {
    Some(match target {
        "es5" => EsVersion::Es5,
        "es2015" => EsVersion::Es2015,
        "es2016" => EsVersion::Es2016,
        "es2017" => EsVersion::Es2017,
        "es2018" => EsVersion::Es2018,
        "es2019" => EsVersion::Es2019,
        "es2020" => EsVersion::Es2020,
        "es2021" => EsVersion::Es2021,
        "es2022" => EsVersion::Es2022,
        "es2023" => EsVersion::Es2023,
        "es2024" => EsVersion::Es2024,
        "esnext" => EsVersion::EsNext,
        _ => return None,
    })
}

pub fn parse_format(format: &str) -> Option<Format> {
    match format {
        "esm" => Some(Format::Esm),
        "cjs" => Some(Format::Cjs),
        _ => None,
    }
}

pub fn lower(input: &[u8], options: &Options) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let mut bundle = Bundle::parse(input).map_err(|message| vec![Diagnostic::new("", message)])?;

    let assets: Vec<String> = bundle.assets().map(String::from).collect();

    let mut requires = Vec::new();
    let mut jsx_imports = Vec::new();
    let mut diagnostics = Vec::new();

    for file in &mut bundle.files {
        if assets.contains(&file.url) {
            continue;
        }

        let Some(kind) = kind(file.kind.as_deref(), &file.url) else {
            continue;
        };

        let Ok(source) = std::str::from_utf8(file.data.as_bytes()) else {
            diagnostics.push(Diagnostic::new(&file.url, "Module is not valid UTF-8"));
            continue;
        };

        match lower_module(source, kind, options) {
            Ok(lowered) => {
                // A file without a recorded type might still load as an ES
                // module, such as through the package "type" field.
                if options.format == Format::Cjs {
                    file.kind = Some("script".into());
                }

                if !lowered.jsx_imports.is_empty() {
                    jsx_imports.push((file.url.clone(), lowered.jsx_imports));
                }

                if lowered.converted {
                    requires.push((file.url.clone(), None));
                } else if !lowered.dynamic_imports.is_empty() {
                    requires.push((file.url.clone(), Some(lowered.dynamic_imports)));
                }

                file.data = Data::Owned(lowered.code.into_bytes());
            }
            Err(errors) => {
                diagnostics.extend(errors.into_iter().map(|(start, end, message)| Diagnostic {
                    url: file.url.clone(),
                    start,
                    end,
                    message,
                }))
            }
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    // The JSX runtime is imported only once JSX is lowered, so the bundle
    // has no resolution for it from the module yet. Use the one the rest of
    // the bundle agrees on.
    for (url, specifiers) in &jsx_imports {
        for specifier in specifiers {
            if let Err(message) = bundle.resolve_like_others(url, specifier) {
                diagnostics.push(Diagnostic::new(url, message));
            }
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    // A module that keeps its own `require()` calls shares their resolutions
    // with its lowered imports, which can't tell them apart once lowered.
    for (url, imports) in &requires {
        for (specifier, start, end) in imports.iter().flatten() {
            if bundle.resolves_differently_as_require(url, specifier) {
                diagnostics.push(Diagnostic {
                    url: url.clone(),
                    start: *start,
                    end: *end,
                    message: format!(
                        "Cannot lower import of '{specifier}' as it resolves to a different module for require()"
                    ),
                });
            }
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    for (url, imports) in requires {
        let specifiers: Option<Vec<String>> = imports.map(|imports| {
            imports
                .into_iter()
                .map(|(specifier, _, _)| specifier)
                .collect()
        });

        bundle.resolve_imports_as_requires(&url, specifiers.as_deref());
    }

    Ok(bundle.serialize())
}

pub struct LoweredModule {
    pub code: Vec<u8>,
    // What the module became, as JSON for the binding to pass on: its
    // extension, the specifiers that lowering added, and the specifiers that
    // now resolve as `require()`.
    pub meta: String,
}

// The module is handled as it would be in a bundle, so one that a bundle would
// leave untouched is returned as it is.
pub fn lower_one(
    url: &str,
    kind: Option<&str>,
    input: &[u8],
    options: &Options,
) -> Result<LoweredModule, Vec<Diagnostic>> {
    let extension = extension_of(url);

    let Some(kind) = self::kind(kind, url) else {
        return Ok(LoweredModule {
            code: input.to_vec(),
            meta: meta(extension, &[], &[]),
        });
    };

    let Ok(source) = std::str::from_utf8(input) else {
        return Err(vec![Diagnostic::new(url, "Module is not valid UTF-8")]);
    };

    let lowered = lower_module(source, kind, options).map_err(|errors| {
        errors
            .into_iter()
            .map(|(start, end, message)| Diagnostic {
                url: url.into(),
                start,
                end,
                message,
            })
            .collect::<Vec<_>>()
    })?;

    let extension = if lowered.converted {
        ".cjs"
    } else if extension == ".jsx" {
        ".js"
    } else {
        extension
    };

    let mut required = lowered.converted_imports;

    for (specifier, _, _) in lowered.dynamic_imports {
        if !required.contains(&specifier) {
            required.push(specifier);
        }
    }

    Ok(LoweredModule {
        code: lowered.code.into_bytes(),
        meta: meta(extension, &lowered.jsx_imports, &required),
    })
}

fn extension_of(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = &path[path.rfind('/').map_or(0, |i| i + 1)..];

    match name.rfind('.') {
        Some(i) if i > 0 => &name[i..],
        _ => "",
    }
}

fn meta(extension: &str, added: &[String], required: &[String]) -> String {
    serde_json::json!({
        "extension": extension,
        "added": added,
        "required": required,
    })
    .to_string()
}

#[derive(Clone, Copy)]
enum Kind {
    Script,
    Module,
    Unambiguous,
}

fn kind(kind: Option<&str>, url: &str) -> Option<Kind> {
    match kind {
        Some("script") => Some(Kind::Script),
        Some("module") => Some(Kind::Module),
        Some(_) => None,
        None => kind_for_extension(url),
    }
}

// Without a recorded type, a '.js' or '.jsx' file may be either CommonJS or an ES module,
// so let the parser decide from the presence of module syntax.
fn kind_for_extension(url: &str) -> Option<Kind> {
    if url.ends_with(".cjs") {
        Some(Kind::Script)
    } else if url.ends_with(".mjs") {
        Some(Kind::Module)
    } else if url.ends_with(".js") || url.ends_with(".jsx") {
        Some(Kind::Unambiguous)
    } else {
        None
    }
}

struct Lowered {
    code: String,
    converted: bool,
    jsx_imports: Vec<String>,
    dynamic_imports: Vec<(String, u32, u32)>,
    // The static imports, exports from and `require()` calls of a converted
    // module, which all resolve as `require()` once it is converted.
    converted_imports: Vec<String>,
}

type Errors = Vec<(u32, u32, String)>;

fn lower_module(source: &str, kind: Kind, options: &Options) -> Result<Lowered, Errors> {
    let Options {
        target,
        format,
        ref jsx_import_source,
    } = *options;

    let cm: Lrc<SourceMap> = Default::default();
    let file = cm.new_source_file(FileName::Anon.into(), source.to_owned());
    let comments = SingleThreadedComments::default();

    let offset = |span: Span| {
        (
            span.lo.0.saturating_sub(file.start_pos.0),
            span.hi.0.saturating_sub(file.start_pos.0),
        )
    };

    let errors = |errors: Vec<(Span, String)>| -> Errors {
        errors
            .into_iter()
            .map(|(span, message)| {
                let (start, end) = offset(span);
                (start, end, message)
            })
            .collect()
    };

    let syntax = Syntax::Es(EsSyntax {
        jsx: true,
        import_attributes: true,
        explicit_resource_management: true,
        // Bare evaluates every module that is not an ES module inside a
        // function wrapper, where returning from the top level is allowed.
        allow_return_outside_function: !matches!(kind, Kind::Module),
        ..EsSyntax::default()
    });

    let mut parser = Parser::new(syntax, StringInput::from(&*file), Some(&comments));

    let parsed = match kind {
        Kind::Script => parser.parse_script().map(Program::Script),
        Kind::Module => parser.parse_module().map(Program::Module),
        Kind::Unambiguous => parser.parse_program(),
    };

    let mut parse_errors: Vec<(Span, String)> = parser
        .take_errors()
        .into_iter()
        .map(|error| (error.span(), error.kind().msg().into_owned()))
        .collect();

    let mut program = match parsed {
        Ok(program) if parse_errors.is_empty() => program,
        Ok(_) => return Err(errors(parse_errors)),
        Err(error) => {
            parse_errors.push((error.span(), error.kind().msg().into_owned()));
            return Err(errors(parse_errors));
        }
    };

    let jsx = contains_jsx(&program);

    // Nothing to lower, so keep the module as it was written.
    if target == EsVersion::EsNext && format == Format::Esm && !jsx {
        return Ok(Lowered {
            code: source.to_owned(),
            converted: false,
            jsx_imports: Vec::new(),
            dynamic_imports: Vec::new(),
            converted_imports: Vec::new(),
        });
    }

    let convert = program.is_module() && format == Format::Cjs;

    let (dynamic_imports, jsx_imports, converted_imports) = GLOBALS.set(&Globals::new(), || {
        let unresolved_mark = Mark::new();
        let top_level_mark = Mark::new();

        let helpers = Helpers::new(false);
        let unused = helpers.data();

        let (dynamic_imports, jsx_imports, converted_imports) = HELPERS.set(&helpers, || {
            program.mutate(resolver(unresolved_mark, top_level_mark, false));

            let mut jsx_imports = Vec::new();

            if jsx {
                let before = imports(&program);

                program.mutate(react::jsx(
                    cm.clone(),
                    Some(&comments),
                    react::Options {
                        runtime: Some(Runtime::Automatic),
                        import_source: Some(jsx_import_source.as_str().into()),
                        ..Default::default()
                    },
                    top_level_mark,
                    unresolved_mark,
                ));

                jsx_imports = imports(&program)
                    .into_iter()
                    .filter(|specifier| !before.contains(specifier))
                    .collect();
            }

            let mut attributes = commonjs::ImportAttributes::new();
            let mut dynamic_imports = Vec::new();

            let converted_imports = if convert {
                imports(&program)
            } else {
                Vec::new()
            };

            if convert {
                let top_level_await = commonjs::check_top_level_await(&program);

                if !top_level_await.is_empty() {
                    return Err(errors(top_level_await));
                }

                commonjs::rewrite_import_meta(&mut program, unresolved_mark);

                attributes = commonjs::collect_import_attributes(&program);
            }

            if format == Format::Cjs {
                dynamic_imports = commonjs::rewrite_dynamic_imports(&mut program, unresolved_mark);
            }

            if target != EsVersion::EsNext {
                program.mutate(transform_from_es_version(
                    unresolved_mark,
                    Some(&comments),
                    target,
                    Assumptions::default(),
                    false,
                ));
            }

            if convert {
                program.mutate(common_js::common_js(
                    Resolver::Default,
                    unresolved_mark,
                    common_js::Config {
                        import_interop: Some(ImportInterop::Swc),
                        ignore_dynamic: true,
                        ..Default::default()
                    },
                    FeatureFlag::default(),
                ));

                commonjs::restore_import_attributes(&mut program, &attributes, unresolved_mark);
            }

            if format == Format::Cjs {
                commonjs::rewrite_import_interop(&mut program);
            }

            Ok((dynamic_imports, jsx_imports, converted_imports))
        })?;

        let helpers = Helpers::from_data(unused);

        commonjs::enable_referenced_helpers(&program, &helpers);

        HELPERS.set(&helpers, || {
            program.mutate(inject_helpers(unresolved_mark));
        });

        program.mutate(hygiene());
        program.mutate(fixer(Some(&comments)));

        Ok::<_, Errors>((dynamic_imports, jsx_imports, converted_imports))
    })?;

    let mut code = Vec::new();

    let mut emitter = Emitter {
        cfg: Config::default().with_target(target),
        cm: cm.clone(),
        comments: Some(&comments),
        wr: JsWriter::new(cm.clone(), "\n", &mut code, None),
    };

    emitter
        .emit_program(&program)
        .map_err(|error| vec![(0, 0, error.to_string())])?;

    Ok(Lowered {
        code: String::from_utf8(code).expect("Codegen produced invalid UTF-8"),
        converted: convert,
        jsx_imports,
        dynamic_imports: dynamic_imports
            .into_iter()
            .map(|(specifier, span)| {
                let (start, end) = offset(span);
                (specifier, start, end)
            })
            .collect(),
        converted_imports,
    })
}

fn contains_jsx(program: &Program) -> bool {
    struct Finder(bool);

    impl Visit for Finder {
        fn visit_jsx_element(&mut self, _: &JSXElement) {
            self.0 = true;
        }

        fn visit_jsx_fragment(&mut self, _: &JSXFragment) {
            self.0 = true;
        }
    }

    let mut finder = Finder(false);
    program.visit_with(&mut finder);
    finder.0
}

// The specifiers of the static imports, exports from, and `require()` calls
// of a module.
fn imports(program: &Program) -> Vec<String> {
    #[derive(Default)]
    struct Collector(Vec<String>);

    impl Collector {
        fn add(&mut self, specifier: String) {
            if !self.0.contains(&specifier) {
                self.0.push(specifier);
            }
        }
    }

    impl Visit for Collector {
        fn visit_import_decl(&mut self, decl: &ImportDecl) {
            self.add(decl.src.value.to_atom_lossy().to_string());
        }

        fn visit_export_all(&mut self, export: &ExportAll) {
            self.add(export.src.value.to_atom_lossy().to_string());
        }

        fn visit_named_export(&mut self, export: &NamedExport) {
            if let Some(src) = &export.src {
                self.add(src.value.to_atom_lossy().to_string());
            }
        }

        fn visit_call_expr(&mut self, call: &CallExpr) {
            call.visit_children_with(self);

            let Callee::Expr(callee) = &call.callee else {
                return;
            };

            let Expr::Ident(ident) = &**callee else {
                return;
            };

            if ident.sym != "require" {
                return;
            }

            if let Some(arg) = call.args.first()
                && let Expr::Lit(Lit::Str(specifier)) = &*arg.expr
            {
                self.add(specifier.value.to_atom_lossy().to_string());
            }
        }
    }

    let mut collector = Collector::default();
    program.visit_with(&mut collector);
    collector.0
}
