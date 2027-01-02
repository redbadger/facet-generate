//! The `code!` macro of `facet_generate`.
//!
//! This crate is a part of `facet_generate`. Do not use it on its own, because
//! it does not follow semver.
//!
//! Use the macro from `facet_generate::generation::code`, which also has its
//! documentation. The macro expands to paths in that module.

mod bare;
mod parse;

use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{quote, quote_spanned};
use syn::{Error, LitStr, Result};

use crate::{
    bare::Invocation,
    parse::{Line, Part},
};

/// Makes a `Code` value from bare code, or from the text of one string
/// literal.
#[proc_macro]
pub fn code(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = TokenStream::from(input);
    let invocation = Invocation::call_site();
    let block = match syn::parse2::<LitStr>(input.clone()) {
        Ok(literal) => parse_string(&literal, invocation.as_ref()),
        Err(_) => match invocation.map(|invocation| bare::parse(&invocation, &input)) {
            Some(Ok(Some(block))) => Ok(block),
            Some(Err(error)) => Err(error),
            Some(Ok(None)) | None => return without_source(input).into(),
        },
    };
    match block {
        Ok((lines, paths)) => expand(&lines, paths),
        Err(error) => error.to_compile_error(),
    }
    .into()
}

/// Returns the lines, and the tokens of the path in each hole.
fn parse_string(
    literal: &LitStr,
    invocation: Option<&Invocation>,
) -> Result<(Vec<Line>, Vec<TokenStream>)> {
    let span = literal.span();
    if invocation.is_some_and(|invocation| invocation.has_comment_beside(literal)) {
        let message = "a comment beside the string is not in the block";
        return Err(Error::new(span, message));
    }
    let lines = parse::parse(&literal.value()).map_err(|message| Error::new(span, message))?;
    let paths = lines
        .iter()
        .flat_map(|line| &line.parts)
        .filter_map(|part| match part {
            Part::Hole { path, .. } => Some(path_tokens(path, span)),
            Part::Text(_) => None,
        })
        .collect();
    Ok((lines, paths))
}

/// The expansion of bare code that has no source text: an error in rustc.
///
/// rust-analyzer never gives a macro the source text. There, the expansion is
/// a `Code` that uses each hole, so that types and navigation work. Without a
/// hole, it can be a `const`, as in rustc.
fn without_source(input: TokenStream) -> TokenStream {
    let holes = bare::paths(input).into_iter().map(|path| quote! { &#path });
    quote! {{
        #[cfg(not(rust_analyzer))]
        ::core::compile_error!(
            "the source text of this block is not available, for example because a \
             `macro_rules!` macro has a value in it. Write the block as a string: `code! {\"…\"}`"
        );
        #(let _ = #holes;)*
        ::facet_generate::generation::code::Code::from_static("")
    }}
}

/// Returns one expression without local variables, because a local variable
/// could hide a variable that a hole names. `paths` has the tokens of each
/// hole, in order.
///
/// Without a hole, the expression can be a `const`.
fn expand(lines: &[Line], paths: Vec<TokenStream>) -> TokenStream {
    if let Some(text) = parse::fixed_text(lines) {
        return quote! { ::facet_generate::generation::code::Code::from_static(#text) };
    }
    let mut paths = paths.into_iter();
    let lines = lines.iter().map(|Line { indent, parts }| {
        let parts = parts.iter().map(|part| match part {
            Part::Text(text) => quote! { ::facet_generate::generation::code::Part::Text(#text) },
            Part::Hole { separator, .. } => {
                expand_hole(&paths.next().unwrap_or_default(), separator.as_deref())
            }
        });
        quote! { (#indent, &[#(#parts),*]) }
    });
    quote! {
        ::facet_generate::generation::code::Code::from_lines(&[#(#lines),*])
    }
}

fn expand_hole(path: &TokenStream, separator: Option<&str>) -> TokenStream {
    // rustc reports a wrong type at the call, so the call is where the path is.
    let location = path.clone().into_iter().next().map(|token| token.span());
    let span = Span::call_site().located_at(location.unwrap_or_else(Span::call_site));
    let module = quote_spanned! {span=> ::facet_generate::generation::code };
    let code = match separator {
        None => quote_spanned! {span=> #module::Insert::to_code(&#path) },
        Some(separator) => {
            quote_spanned! {span=> #module::InsertList::joined(&#path, #separator) }
        }
    };
    quote! { ::facet_generate::generation::code::Part::Hole(#code) }
}

/// Gives the path the span of the literal, so that its names resolve where
/// the literal is, and rustc reports an error there.
fn path_tokens(path: &str, span: Span) -> TokenStream {
    let tokens: TokenStream = path.parse().expect("the parser checked the path");
    tokens
        .into_iter()
        .map(|mut token: TokenTree| {
            token.set_span(span);
            token
        })
        .collect()
}
