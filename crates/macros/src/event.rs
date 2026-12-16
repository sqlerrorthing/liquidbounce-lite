use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Path};

pub fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    let mut krate: Path = syn::parse_quote!(::events);
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("event")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("crate") {
                krate = meta.value()?.parse()?;
                Ok(())
            } else {
                Err(meta.error("expected `crate = path`"))
            }
        })?;
    }

    let mut cancel = None;
    if let Data::Struct(data) = &input.data {
        for (index, field) in data.fields.iter().enumerate() {
            for attr in field.attrs.iter().filter(|a| a.path().is_ident("event")) {
                attr.parse_nested_meta(|meta| {
                    if meta.path.is_ident("cancel") {
                        if cancel.is_some() {
                            return Err(meta.error("only one field can be `#[event(cancel)]`"));
                        }
                        cancel = Some(match (&data.fields, &field.ident) {
                            (Fields::Named(_), Some(ident)) => quote!(#ident),
                            _ => {
                                let index = syn::Index::from(index);
                                quote!(#index)
                            }
                        });
                        Ok(())
                    } else {
                        Err(meta.error("expected `cancel`"))
                    }
                })?;
            }
        }
    }

    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let cancellable = cancel.map(|field| {
        quote! {
            impl #impl_generics #krate::Cancellable for #ident #ty_generics #where_clause {
                fn is_cancelled(&self) -> bool {
                    self.#field
                }

                fn set_cancelled(&mut self, cancelled: bool) {
                    self.#field = cancelled;
                }
            }
        }
    });

    Ok(quote! {
        impl #impl_generics #krate::Event for #ident #ty_generics #where_clause {}
        #cancellable
    })
}
