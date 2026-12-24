use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Block, Expr, ExprCall, ExprMethodCall, ExprTry, GenericArgument, Ident, Path, Stmt, Token, Type,
};

/// `env, expression`
struct Input {
    env: Expr,
    chain: Expr,
}

impl Parse for Input {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let env = input.parse()?;
        input.parse::<Token![,]>()?;
        let chain = input.parse()?;
        input.parse::<Option<Token![,]>>()?;
        Ok(Self { env, chain })
    }
}

/// An expression that `env` is already passed to.
struct Lowered {
    tokens: TokenStream,
    /// Whether it makes a new value. Otherwise it is one of the caller's, which is only
    /// borrowed.
    owned: bool,
}

struct Lowering {
    env: Expr,
    /// The path to the module with `Probe`.
    cast: Path,
    /// What has to run before the expression: `env` is borrowed while a call evaluates its
    /// arguments, so those that need it too cannot stay in place.
    before: Vec<TokenStream>,
}

pub fn expand(input: TokenStream, cast: Path) -> syn::Result<TokenStream> {
    let Input { env, chain } = syn::parse2(input)?;
    let mut lowering = Lowering {
        env,
        cast,
        before: Vec::new(),
    };
    let Lowered { tokens, .. } = lowering.lower(&chain)?;
    let before = lowering.before;
    Ok(if before.is_empty() {
        tokens
    } else {
        quote!({ #(#before)* #tokens })
    })
}

impl Lowering {
    fn lower(&mut self, expr: &Expr) -> syn::Result<Lowered> {
        let owned = |tokens| Lowered {
            tokens,
            owned: true,
        };
        Ok(match expr {
            Expr::Paren(paren) => self.lower(&paren.expr)?,
            Expr::Group(group) => self.lower(&group.expr)?,
            Expr::Reference(reference) => {
                let and = &reference.and_token;
                let mutability = &reference.mutability;
                let tokens = self.lower(&reference.expr)?.tokens;
                Lowered {
                    tokens: quote!(#and #mutability #tokens),
                    owned: false,
                }
            }
            Expr::MethodCall(call) => match cast_target(call)? {
                Some(target) => self.cast(&call.receiver, target)?,
                None => owned(self.method(call)?),
            },
            Expr::Call(call) => owned(self.function(call)?),
            Expr::Block(block) if block.attrs.is_empty() && block.label.is_none() => {
                owned(rust(&block.block))
            }
            _ => {
                if let Some(error) = find_call(expr) {
                    return Err(error);
                }
                Lowered {
                    tokens: expr.to_token_stream(),
                    owned: false,
                }
            }
        })
    }

    fn method(&mut self, call: &ExprMethodCall) -> syn::Result<TokenStream> {
        let receiver = self.lower(&call.receiver)?;
        let receiver = if receiver.owned && call.args.iter().any(needs_env) {
            // Java evaluates it before the arguments.
            self.store(&receiver.tokens)
        } else {
            receiver.tokens
        };
        let args = self.args(&call.args)?;
        let (env, name, turbofish) = (&self.env, &call.method, &call.turbofish);
        Ok(quote!(#receiver.#name #turbofish (#env #(, #args)*)?))
    }

    /// A static method, a constructor or a static field.
    fn function(&mut self, call: &ExprCall) -> syn::Result<TokenStream> {
        let args = self.args(&call.args)?;
        let (env, function) = (&self.env, &call.func);
        Ok(quote!(#function(#env #(, #args)*)?))
    }

    fn args(&mut self, args: &Punctuated<Expr, Token![,]>) -> syn::Result<Vec<TokenStream>> {
        args.iter()
            .map(|arg| {
                let tokens = self.lower(arg)?.tokens;
                Ok(if needs_env(arg) {
                    self.store(&tokens)
                } else {
                    tokens
                })
            })
            .collect()
    }

    fn cast(&mut self, object: &Expr, target: &Type) -> syn::Result<Lowered> {
        let object = self.lower(object)?;
        let owned = object.owned;
        let (object, method) = if owned {
            (object.tokens, quote!(owned))
        } else {
            let object = object.tokens;
            (quote!(&#object), quote!(borrowed))
        };
        let (env, cast) = (&self.env, &self.cast);
        let object_ident = Ident::new("object", Span::mixed_site());
        let direction = Ident::new("direction", Span::mixed_site());
        // Unlike a variable, what is matched on lives as long as the whole chain.
        let tokens = quote!(match #object {
            #object_ident => {
                #[allow(unused_imports)]
                use #cast::{IsDown as _, IsUp as _};
                let #direction = (&#cast::Probe::<_, #target>::of(&#object_ident)).direction();
                #direction.#method::<_, #target>(#env, #object_ident)?
            }
        });
        Ok(Lowered { tokens, owned })
    }

    /// Evaluates something before the expression, and returns the variable it is in.
    fn store(&mut self, tokens: &TokenStream) -> TokenStream {
        let name = format_ident!("value_{}", self.before.len(), span = Span::mixed_site());
        self.before.push(quote!(let #name = #tokens;));
        name.to_token_stream()
    }
}

/// The type of `.to::<Type>()`.
fn cast_target(call: &ExprMethodCall) -> syn::Result<Option<&Type>> {
    if call.method != "to" {
        return Ok(None);
    }
    let types = call.turbofish.as_ref().map(|types| &types.args);
    match types.and_then(|types| types.first()) {
        Some(GenericArgument::Type(target))
            if call.args.is_empty() && types.is_some_and(|types| types.len() == 1) =>
        {
            Ok(Some(target))
        }
        _ => Err(syn::Error::new(
            call.method.span(),
            "a cast is written `.to::<Class>()`",
        )),
    }
}

/// Rust code in `{ }`, without the braces if they are only there for the macro.
fn rust(block: &Block) -> TokenStream {
    match &block.stmts[..] {
        [Stmt::Expr(expr, None)] => quote!((#expr)),
        _ => block.to_token_stream(),
    }
}

/// Whether an argument may use `env` itself.
fn needs_env(arg: &Expr) -> bool {
    match arg {
        Expr::Paren(paren) => needs_env(&paren.expr),
        Expr::Group(group) => needs_env(&group.expr),
        Expr::Reference(reference) => needs_env(&reference.expr),
        Expr::MethodCall(_) | Expr::Call(_) | Expr::Block(_) => true,
        // Has no calls, or is an error.
        _ => false,
    }
}

/// Calls inside of operators and the like could be meant for Java or for Rust.
fn find_call(expr: &Expr) -> Option<syn::Error> {
    #[derive(Default)]
    struct Finder(Option<syn::Error>);

    impl Finder {
        fn found(&mut self, span: Span, message: &str) {
            self.0.get_or_insert_with(|| syn::Error::new(span, message));
        }
    }

    impl<'ast> Visit<'ast> for Finder {
        fn visit_expr_try(&mut self, node: &'ast ExprTry) {
            self.found(
                node.question_token.span(),
                "every call in `java!` has its `?` already",
            );
        }

        fn visit_expr_call(&mut self, node: &'ast ExprCall) {
            self.found(node.span(), RUST_IN_BRACES);
        }

        fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
            self.found(node.span(), RUST_IN_BRACES);
        }

        fn visit_expr(&mut self, node: &'ast Expr) {
            if self.0.is_none() {
                visit::visit_expr(self, node);
            }
        }
    }

    let mut finder = Finder::default();
    finder.visit_expr(expr);
    finder.0
}

const RUST_IN_BRACES: &str =
    "only chains of calls are Java here; put Rust code in `{ }`, or this outside of `java!`";

#[cfg(test)]
mod tests {
    use quote::quote;

    use super::expand;

    fn expanded(input: proc_macro2::TokenStream) -> Result<String, String> {
        expand(input, syn::parse_quote!(cast))
            .map(|tokens| tokens.to_string())
            .map_err(|error| error.to_string())
    }

    #[test]
    fn arguments_that_need_env_run_before_the_call() {
        let nested = quote!(env, a.first().call(b.second(), &c, { rust(env) }, 1 + d));
        let by_hand = quote!({
            let value_0 = a.first(env)?;
            let value_1 = b.second(env)?;
            let value_2 = (rust(env));
            value_0.call(env, value_1, &c, value_2, 1 + d)?
        });
        assert_eq!(expanded(nested), Ok(by_hand.to_string()));
    }

    #[test]
    fn calls_that_could_be_rust_or_java_are_errors() {
        let error = expanded(quote!(env, list.get(list.size() - 1))).unwrap_err();
        assert!(error.contains("put Rust code in `{ }`"), "{error}");
        let error = expanded(quote!(env, list.size()?)).unwrap_err();
        assert!(error.contains("`?` already"), "{error}");
        let error = expanded(quote!(env, list.get(0).to(Slot))).unwrap_err();
        assert!(error.contains(".to::<Class>()"), "{error}");
    }
}
