//! Writes the code that reads and writes a type as JSON, for `json`.
//!
//! It knows structs and enums, also generic ones. A struct is an object, one without
//! names is a list, and one with a single thing in it is just that. An enum is `"name"`
//! or `{"name": what is in it}`. `#[json(...)]` can say:
//!
//! - of a type: `rename_all` (as in "snake_case", "camelCase" or "kebab-case"), `default`
//!   (what is missing is as in `Default`), `deny_unknown_fields`, and `first` (a function
//!   that changes the `Value` before it's read, for older and shorter forms)
//! - of an enum: `tag` (the key among its fields that says which one it is), with
//!   `content` (the key of everything else), or `untagged` (the first one that fits)
//! - of a variant: `rename`, `alias` for each other name it can be read by, and `other`
//!   (it stands for all names that aren't known)
//! - of a field: also `default`, on its own or with a function that makes it,
//!   `skip`, `skip_serializing`, `skip_serializing_if` (a function), `flatten` (its fields
//!   are among these), `deserialize_with` (a function that takes any `Source`) and
//!   `serialize_with` (a function that gives what is written instead)
//!
//! Owns: the code that a type gets, and the words in `#[json(...)]`.
//! Never: reads or writes JSON itself, except for the quotes around a name, which can only be one that needs no escapes.
//! Instead: the code calls what is in `json`.
//! Distrusts: nothing. It only ever sees our own source, while that is built.
mod code;
use code::{from_json, parse, to_json, Type};
use proc_macro::{Delimiter, TokenStream, TokenTree};

type Tokens = std::iter::Peekable<proc_macro::token_stream::IntoIter>;

fn derive(s: TokenStream, make: fn(&Type) -> Result<String, String>) -> TokenStream {
    let code = match parse(s).and_then(|t| make(&t)) {
        Ok(code) => format!("const _: () = {{ {code} }};"),
        Err(why) => format!("::core::compile_error!({why:?});"),
    };
    code.parse().unwrap_or_else(|e| panic!("{e}: {code}"))
}

#[proc_macro_derive(FromJson, attributes(json))]
pub fn derive_from(s: TokenStream) -> TokenStream {
    derive(s, from_json)
}
#[proc_macro_derive(ToJson, attributes(json))]
pub fn derive_to(s: TokenStream) -> TokenStream {
    derive(s, to_json)
}
