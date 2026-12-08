//! `#[extension]`: put it on the `impl Extension for T` block and the extension
//! declares, to the daemon, exactly the hooks the block overrides.
//!
//! ```ignore
//! #[pdo_extension_kit::extension]
//! impl Extension for Guard {
//!     fn manifest(&self) -> Manifest { /* … */ }
//!     fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization { /* … */ }
//! }
//! ```
//!
//! declares `authorize` and nothing else: the daemon never sends the others.
//! The attribute adds `fn hooks()` to the block, so the declaration cannot
//! drift from the code. Without it, an extension declares nothing and the
//! daemon calls every hook (correct, slower).

use proc_macro::TokenStream;
use quote::quote;
use syn::{ImplItem, ItemImpl};

/// The hooks each overridden method of the trait puts on the wire. A method
/// the default of another one delegates to declares both: `node_env` is what
/// the default `session_env` answers for a Node.
const HOOKS: &[(&str, &[&str])] = &[
    ("identify", &["Identify"]),
    ("admit", &["Admit"]),
    ("display_name", &["DisplayName"]),
    ("authorize", &["Authorize"]),
    ("on_create", &["OnCreate"]),
    ("on_create_with_data", &["OnCreate"]),
    ("validate_create", &["ValidateCreate"]),
    ("on_event", &["OnEvent"]),
    ("node_env", &["NodeEnv", "SessionEnv"]),
    ("session_env", &["SessionEnv"]),
    ("node_preamble", &["NodePreamble", "SessionPreamble"]),
    ("session_preamble", &["SessionPreamble"]),
    ("trigger_suspension", &["TriggerSuspension"]),
    ("git_env", &["GitEnv"]),
    ("bug_report_destinations", &["BugReportDestinations"]),
    ("receive_bug_report", &["ReceiveBugReport"]),
    ("guard_ended", &["GuardEnded"]),
];

#[proc_macro_attribute]
pub fn extension(attribute: TokenStream, item: TokenStream) -> TokenStream {
    if !attribute.is_empty() {
        return error(
            proc_macro2::TokenStream::from(attribute),
            "#[extension] takes no argument: it reads the hooks from the impl block",
        );
    }
    let mut block: ItemImpl = match syn::parse(item) {
        Ok(block) => block,
        Err(e) => return e.to_compile_error().into(),
    };
    let is_extension = block
        .trait_
        .as_ref()
        .and_then(|(_, path, _)| path.segments.last())
        .is_some_and(|segment| segment.ident == "Extension");
    if !is_extension {
        return syn::Error::new_spanned(&block, "#[extension] goes on `impl Extension for …`")
            .to_compile_error()
            .into();
    }
    let methods: Vec<String> = block
        .items
        .iter()
        .filter_map(|item| match item {
            ImplItem::Fn(function) => Some(function.sig.ident.to_string()),
            _ => None,
        })
        .collect();
    if methods.iter().any(|m| m == "hooks") {
        return syn::Error::new_spanned(
            &block,
            "#[extension] writes `hooks` itself: remove it, or remove the attribute",
        )
        .to_compile_error()
        .into();
    }
    let mut declared: Vec<&str> = Vec::new();
    for method in &methods {
        for (name, hooks) in HOOKS {
            if name == method {
                for hook in *hooks {
                    if !declared.contains(hook) {
                        declared.push(hook);
                    }
                }
            }
        }
    }
    let variants = declared
        .iter()
        .map(|hook| syn::Ident::new(hook, proc_macro2::Span::call_site()));
    let hooks: ImplItem = syn::parse_quote! {
        fn hooks(&self) -> ::core::option::Option<::pdo_extension_kit::extension_api::channel::HookSet> {
            ::core::option::Option::Some(::pdo_extension_kit::extension_api::channel::HookSet::of([
                #( ::pdo_extension_kit::extension_api::channel::Hook::#variants ),*
            ]))
        }
    };
    block.items.push(hooks);
    quote!(#block).into()
}

fn error(at: proc_macro2::TokenStream, message: &str) -> TokenStream {
    syn::Error::new_spanned(at, message)
        .to_compile_error()
        .into()
}
