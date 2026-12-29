//! A plugin author's use of `code!`: the TypeScript effect handler that Crux
//! generates.
//!
//! The expected text is the output of the plugin in Crux, which writes it with
//! `writeln!` and the functions in `indent`.

#![cfg(feature = "typescript")]

use facet_generate::{
    generation::{
        CodeGeneratorConfig,
        code::{Code, code},
        indent::{IndentConfig, IndentedWriter},
        typescript::code,
    },
    reflection::format::{Format, QualifiedTypeName},
};
use heck::ToLowerCamelCase as _;

/// An effect enum.
struct Effect {
    name: &'static str,
    variants: Vec<Variant>,
}

/// A variant of the effect enum, and the operation that it carries.
struct Variant {
    name: &'static str,
    doc: &'static [&'static str],
    operation: Format,
    shape: Shape,
}

/// How the shell handles an operation.
enum Shape {
    /// The handler resolves the request itself, with bytes.
    Legacy,
    /// The handler sends each item to a sink.
    Stream(Output),
    /// The handler returns a promise of the output.
    Request(Output),
    /// `Core` handles the operation, so the handler method is optional.
    Render,
    /// The operation has no output.
    Notify,
}

/// The value that resolves a request.
struct Output {
    ty: Format,
    /// Stands in for the output of `bincode::typescript::write_serialize_value`,
    /// which a plugin gets with `Code::from_writer`.
    serialize: Code,
}

fn handler_api(effect: &Effect, config: &CodeGeneratorConfig) -> Code {
    let sink = sink();
    let handler = handler(effect, config);
    let dispatcher = dispatcher(effect);

    code! {

        $sink

        $handler

        $dispatcher
    }
}

fn sink() -> Code {
    code! {
        /**
         * Receives the items of a streaming effect.
         *
         * Every item sent is one resolution of the request that started the stream.
         */
        export interface EffectSink<T> {
            send(item: T): void;
        }
    }
}

fn handler(effect: &Effect, config: &CodeGeneratorConfig) -> Code {
    let doc = code::doc(&[
        &format!("Handles every effect `{}` can carry.", effect.name),
        "",
        "`EffectDispatcher` resolves each request for you, so there is no",
        "`resolve` to call at the wrong time or with the wrong bytes.",
    ]);
    let methods: Vec<Code> = effect.variants.iter().map(|v| method(v, config)).collect();

    code! {
        $doc
        export interface EffectHandler {
            $methods
        }
    }
}

/// The method of the `EffectHandler` interface for `variant`.
fn method(variant: &Variant, config: &CodeGeneratorConfig) -> Code {
    let doc = code::doc(variant.doc);
    let method = method_name(variant);
    let operation = code::render_type(&variant.operation, config);

    match &variant.shape {
        Shape::Legacy => code! {
            $doc
            $method(operation: $operation, requestId: uint32, resolve: (bytes: Uint8Array) => void): void;
        },
        Shape::Stream(output) => {
            let item = code::render_type(&output.ty, config);
            code! {
                $doc
                $method(operation: $operation, sink: EffectSink<$item>): void;
            }
        }
        Shape::Request(output) => {
            let output = code::render_type(&output.ty, config);
            code! {
                $doc
                $method(operation: $operation): Promise<$output>;
            }
        }
        Shape::Render => {
            let doc = code::doc(&[
                &format!(
                    "`Core` handles `{}` itself, so this is optional; implement it",
                    variant.name
                ),
                "only if you drive `EffectDispatcher` yourself.",
            ]);
            code! {
                $doc
                $method?(operation: $operation): void;
            }
        }
        Shape::Notify => code! {
            $doc
            $method(operation: $operation): void;
        },
    }
}

fn dispatcher(effect: &Effect) -> Code {
    let name = Code::raw(effect.name);
    // The module of the effect can't import `Request`, so `dispatch` takes any
    // value with the same shape.
    let request = code! {
        { readonly id: uint32; readonly effect: $name }
    };
    let cases: Vec<Code> = effect.variants.iter().map(case).collect();

    code! {
        /**
         * Routes each request to an `EffectHandler` and resolves it for you:
         * never for a notification, once for a request, once per item for a
         * stream.
         */
        export class EffectDispatcher {
            constructor(
                private readonly handler: EffectHandler,
                private readonly resolve: (id: uint32, bytes: Uint8Array) => void,
            ) {}

            /** Route `request` to the `EffectHandler`, and resolve it with its `id`. */
            public dispatch(request: $request): void;
            /** Route `effect`, the effect of the request `id`, to the `EffectHandler`. */
            public dispatch(effect: $name, id: uint32): void;
            public dispatch(target: $name | $request, requestId?: uint32): void {
                if (requestId === undefined) {
                    const request = target as $request;
                    this.dispatch(request.effect, request.id);
                    return;
                }
                const id = requestId;
                const effect = target as $name;
                switch (effect.kind) {
                    $cases
                }
            }
        }
    }
}

/// The `case` of the dispatcher for `variant`.
fn case(variant: &Variant) -> Code {
    let kind = code::string_literal(variant.name);
    let call = call(variant);

    code! {
        case $kind: {
            $call
            break;
        }
    }
}

/// The call of the handler method for `variant`.
fn call(variant: &Variant) -> Code {
    let method = method_name(variant);

    match &variant.shape {
        Shape::Legacy => code! {
            this.handler.$method(effect.value, id, (bytes) => this.resolve(id, bytes));
        },
        Shape::Stream(item) => {
            let resolve = resolve(item);
            code! {
                this.handler.$method(effect.value, {
                    send: (item) => {
                        $resolve
                    },
                });
            }
        }
        Shape::Request(output) => {
            let resolve = resolve(output);
            code! {
                void this.handler.$method(effect.value).then((output) => {
                    $resolve
                });
            }
        }
        Shape::Render => code! { this.handler.$method?.(effect.value); },
        Shape::Notify => code! { this.handler.$method(effect.value); },
    }
}

fn resolve(output: &Output) -> Code {
    let serialize = &output.serialize;
    code! {
        const serializer = new BincodeSerializer();
        $serialize
        this.resolve(id, serializer.getBytes());
    }
}

/// A name in lower camel case is an identifier, so the key doesn't have quotes
/// and can also follow a `.`.
fn method_name(variant: &Variant) -> Code {
    code::property_key(&variant.name.to_lower_camel_case())
}

fn write(code: &Code) -> String {
    let mut out = Vec::new();
    code.write(&mut IndentedWriter::new(&mut out, IndentConfig::Space(4)))
        .unwrap();
    String::from_utf8(out).unwrap()
}

fn root(name: &str) -> Format {
    Format::TypeName(QualifiedTypeName::root(name.to_string()))
}

#[test]
fn the_handler_api_is_the_output_of_the_crux_plugin() {
    let effect = Effect {
        name: "Effect",
        variants: vec![
            Variant {
                name: "Render",
                doc: &["The interface does not show this doc."],
                operation: Format::TypeName(QualifiedTypeName::namespaced(
                    "crux_core".to_string(),
                    "RenderOperation".to_string(),
                )),
                shape: Shape::Render,
            },
            Variant {
                name: "Http",
                doc: &[
                    "Fetch `url`.",
                    "",
                    "The handler method for this operation carries this doc, in each language.",
                ],
                operation: root("HttpRequest"),
                shape: Shape::Request(Output {
                    ty: root("HttpResult"),
                    serialize: Code::raw("serializeHttpResult(output, serializer);"),
                }),
            },
            Variant {
                name: "Subscribe",
                doc: &["Receive a message each time one arrives."],
                operation: root("Subscribe"),
                shape: Shape::Stream(Output {
                    ty: root("Message"),
                    serialize: Code::raw("item.serialize(serializer);"),
                }),
            },
            Variant {
                name: "Legacy",
                doc: &[],
                operation: root("LegacyOperation"),
                shape: Shape::Legacy,
            },
        ],
    };
    let config = CodeGeneratorConfig::new("shared".to_string());

    assert_eq!(write(&handler_api(&effect, &config)), EXPECTED);
}

/// The Crux snapshot doesn't have a notification.
#[test]
fn a_notification_is_only_a_call() {
    let variant = Variant {
        name: "PlaySound",
        doc: &["Play a sound."],
        operation: root("PlaySound"),
        shape: Shape::Notify,
    };
    let config = CodeGeneratorConfig::new("shared".to_string());

    assert_eq!(
        write(&method(&variant, &config)),
        "/** Play a sound. */\nplaySound(operation: PlaySound): void;\n"
    );
    assert_eq!(
        write(&call(&variant)),
        "this.handler.playSound(effect.value);\n"
    );
}

/// Copied from `crux_core__type_generation__facet__plugins__tests__handler_typescript.snap`
/// in Crux.
const EXPECTED: &str = r#"
/**
 * Receives the items of a streaming effect.
 *
 * Every item sent is one resolution of the request that started the stream.
 */
export interface EffectSink<T> {
    send(item: T): void;
}

/**
 * Handles every effect `Effect` can carry.
 *
 * `EffectDispatcher` resolves each request for you, so there is no
 * `resolve` to call at the wrong time or with the wrong bytes.
 */
export interface EffectHandler {
    /**
     * `Core` handles `Render` itself, so this is optional; implement it
     * only if you drive `EffectDispatcher` yourself.
     */
    render?(operation: CruxCore.RenderOperation): void;
    /**
     * Fetch `url`.
     *
     * The handler method for this operation carries this doc, in each language.
     */
    http(operation: HttpRequest): Promise<HttpResult>;
    /** Receive a message each time one arrives. */
    subscribe(operation: Subscribe, sink: EffectSink<Message>): void;
    legacy(operation: LegacyOperation, requestId: uint32, resolve: (bytes: Uint8Array) => void): void;
}

/**
 * Routes each request to an `EffectHandler` and resolves it for you:
 * never for a notification, once for a request, once per item for a
 * stream.
 */
export class EffectDispatcher {
    constructor(
        private readonly handler: EffectHandler,
        private readonly resolve: (id: uint32, bytes: Uint8Array) => void,
    ) {}

    /** Route `request` to the `EffectHandler`, and resolve it with its `id`. */
    public dispatch(request: { readonly id: uint32; readonly effect: Effect }): void;
    /** Route `effect`, the effect of the request `id`, to the `EffectHandler`. */
    public dispatch(effect: Effect, id: uint32): void;
    public dispatch(target: Effect | { readonly id: uint32; readonly effect: Effect }, requestId?: uint32): void {
        if (requestId === undefined) {
            const request = target as { readonly id: uint32; readonly effect: Effect };
            this.dispatch(request.effect, request.id);
            return;
        }
        const id = requestId;
        const effect = target as Effect;
        switch (effect.kind) {
            case "Render": {
                this.handler.render?.(effect.value);
                break;
            }
            case "Http": {
                void this.handler.http(effect.value).then((output) => {
                    const serializer = new BincodeSerializer();
                    serializeHttpResult(output, serializer);
                    this.resolve(id, serializer.getBytes());
                });
                break;
            }
            case "Subscribe": {
                this.handler.subscribe(effect.value, {
                    send: (item) => {
                        const serializer = new BincodeSerializer();
                        item.serialize(serializer);
                        this.resolve(id, serializer.getBytes());
                    },
                });
                break;
            }
            case "Legacy": {
                this.handler.legacy(effect.value, id, (bytes) => this.resolve(id, bytes));
                break;
            }
        }
    }
}
"#;
