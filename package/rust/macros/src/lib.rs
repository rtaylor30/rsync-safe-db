//! Derive macro support for `rsync_safe_db`.
//!
//! See the [`IsEntity`](rsync_safe_db::IsEntity) trait for details.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr};

/// Derives [`rsync_safe_db::IsEntity`] (and the deserialization machinery) for a struct or enum.
///
/// # Structs
///
/// On a struct, the derive walks the named fields and routes each one based on a helper
/// attribute:
///
/// - `#[id]` (or a field literally named `id`): the entity's identifier.
/// - `#[property]`: serialized data. The field must be `serde::Serialize` (for marshaling) and
///   `serde::Deserialize` (for unmarshaling).
/// - `#[attribute]`: a child entity. The field's type must implement `IsEntity`.
/// - Unmarked fields are ignored by serialization, but note that `Self` is constructed field by
///   field during deserialization, so every field must be covered (id/property/attribute).
///
/// The entity type string defaults to the struct's name and can be overridden with
/// `#[entity(type = "my_type")]`.
///
/// Besides the `IsEntity` impl, the struct derive generates a `__unmarshal` constructor used by the
/// enum's deserialization dispatch.
///
/// # Enums
///
/// On an enum, the derive generates:
/// - a dispatching `IsEntity` impl delegating to each variant's single inner field,
/// - `TryFrom<Enum>` for each variant's inner type (the downcast used when attaching children),
/// - an [`rsync_safe_db::Unmarshal`] impl that dispatches on `entity_type` to reconstruct the
///   correct variant.
///
/// Every variant must have exactly one unnamed field whose type also derives `Entity`.
#[proc_macro_derive(Entity, attributes(id, property, attribute, entity))]
pub fn derive_entity(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as DeriveInput);
    expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let name = &input.ident;

    match &input.data {
        Data::Struct(s) => {
            let entity_type = get_entity_type(&input)?.unwrap_or_else(|| name.to_string());
            let entity_type = LitStr::new(&entity_type, name.span());
            Ok(expand_struct(name, s, &entity_type))
        }
        Data::Enum(e) => Ok(expand_enum(name, e)),
        _ => Err(syn::Error::new_spanned(
            name,
            "Entity can only be derived for structs and enums",
        )),
    }
}

/// Reads `#[entity(type = "...")]` from the item's attributes.
fn get_entity_type(input: &DeriveInput) -> syn::Result<Option<String>> {
    for attr in &input.attrs {
        if attr.path().is_ident("entity") {
            let mut value = None;
            attr.parse_nested_meta(|m| {
                if m.path.is_ident("type") {
                    let s: LitStr = m.value()?.parse()?;
                    value = Some(s.value());
                    Ok(())
                } else {
                    Err(m.error("unsupported #[entity] key; expected `type`"))
                }
            })?;
            return Ok(value);
        }
    }
    Ok(None)
}

/// Classifies a struct's fields into id / properties / attributes.
fn classify_fields(
    fields: &syn::punctuated::Punctuated<syn::Field, syn::token::Comma>,
) -> (Option<&syn::Field>, Vec<&syn::Field>, Vec<&syn::Field>) {
    let mut id_field = None;
    let mut properties = Vec::new();
    let mut attributes = Vec::new();

    for f in fields {
        let is_id = f.attrs.iter().any(|a| a.path().is_ident("id"))
            || f.ident.as_ref().map(|i| *i == "id").unwrap_or(false);
        let is_property = f.attrs.iter().any(|a| a.path().is_ident("property"));
        let is_attribute = f.attrs.iter().any(|a| a.path().is_ident("attribute"));

        if is_id {
            id_field = Some(f);
        } else if is_attribute {
            attributes.push(f);
        } else if is_property {
            properties.push(f);
        }
    }

    (id_field, properties, attributes)
}

fn expand_struct(
    name: &syn::Ident,
    s: &syn::DataStruct,
    entity_type: &LitStr,
) -> proc_macro2::TokenStream {
    let fields = match &s.fields {
        Fields::Named(named) => &named.named,
        _ => panic!("Entity derive only supports structs with named fields"),
    };

    let (id_field, properties, attributes) = classify_fields(fields);

    let id_ident = id_field
        .expect("Entity derive requires an `id` field (or a field marked #[id])")
        .ident
        .clone()
        .unwrap();

    // --- marshal side (Entity impl) ---
    let prop_inserts = properties.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let key = ident.to_string();
        quote! {
            __map.insert(
                #key.to_string(),
                ::rsync_safe_db::serde_json::to_value(&self.#ident)
                    .expect("property must be JSON serializable"),
            );
        }
    });

    let attr_inserts = attributes.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let key = ident.to_string();
        quote! {
            __map.insert(#key, &self.#ident as &dyn ::rsync_safe_db::IsEntity);
        }
    });

    // --- unmarshal side (constructor) ---
    // `R` is the registry/sum type (e.g. `All`). Children are stored in the index as `R` and
    // downcast to the field type via `TryInto`, so this constructor is generic over `R` and does
    // not need to name the enum directly.
    let mut bounds: Vec<proc_macro2::TokenStream> = Vec::new();
    if !attributes.is_empty() {
        bounds.push(quote!(R: ::std::clone::Clone));
        for f in &attributes {
            let ty = &f.ty;
            bounds.push(quote!(R: ::std::convert::TryInto<#ty>));
        }
    }
    let where_clause = if bounds.is_empty() {
        quote!()
    } else {
        quote!(where #(#bounds),*)
    };

    // Bind each field from the record, then construct `Self` by name.
    let id_bind = quote! {
        let #id_ident = record.id;
    };

    let prop_binds = properties.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let ty = &f.ty;
        let key = ident.to_string();
        quote! {
            let #ident: #ty = record.properties.get(#key)
                .and_then(|v| ::rsync_safe_db::serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
        }
    });

    let attr_binds = attributes.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let ty = &f.ty;
        let key = ident.to_string();
        quote! {
            let #ident: #ty = {
                let __id = *record.attributes.get(#key)
                    .expect(concat!("entity `", #entity_type, "`: missing attribute `", #key, "`"));
                let __child = index.get(&__id)
                    .expect(concat!("entity `", #entity_type, "`: attribute `", #key, "` not in index"))
                    .clone();
                match ::std::convert::TryInto::try_into(__child) {
                    ::std::result::Result::Ok(__v) => __v,
                    ::std::result::Result::Err(_) =>
                        panic!(concat!("entity `", #entity_type, "`: attribute `", #key, "` wrong type")),
                }
            };
        }
    });

    let mut field_idents: Vec<proc_macro2::Ident> = vec![id_ident.clone()];
    for f in &properties {
        field_idents.push(f.ident.clone().unwrap());
    }
    for f in &attributes {
        field_idents.push(f.ident.clone().unwrap());
    }

    quote! {
        impl ::rsync_safe_db::IsEntity for #name {
            fn id(&self) -> ::rsync_safe_db::uuid::Uuid {
                self.#id_ident
            }

            fn entity_type(&self) -> &'static str {
                #entity_type
            }

            fn marshal_properties(&self)
                -> ::rsync_safe_db::serde_json::Map<String, ::rsync_safe_db::serde_json::Value>
            {
                let mut __map = ::rsync_safe_db::serde_json::Map::new();
                #(#prop_inserts)*
                __map
            }

            fn attributes(&self)
                -> ::std::collections::BTreeMap<&'static str, &dyn ::rsync_safe_db::IsEntity>
            {
                let mut __map = ::std::collections::BTreeMap::new();
                #(#attr_inserts)*
                __map
            }
        }

        impl #name {
            /// The entity type discriminator, as a const (used by enum dispatch).
            pub const __ENTITY_TYPE: &'static str = #entity_type;

            /// Reconstruct this entity from a parsed record, resolving child attributes from
            /// `index` (already-built registry values, keyed by id).
            pub fn __unmarshal<R>(
                record: &::rsync_safe_db::Record,
                index: &::std::collections::HashMap<::rsync_safe_db::uuid::Uuid, R>,
            ) -> Self
            #where_clause
            {
                #id_bind
                #(#prop_binds)*
                #(#attr_binds)*
                Self { #(#field_idents),* }
            }
        }
    }
}

/// A variant paired with its single inner type.
struct Variant {
    ident: syn::Ident,
    inner: syn::Type,
}

fn expand_enum(name: &syn::Ident, e: &syn::DataEnum) -> proc_macro2::TokenStream {
    let variants: Vec<Variant> = e
        .variants
        .iter()
        .map(|v| {
            match &v.fields {
                Fields::Unnamed(u) if u.unnamed.len() == 1 => Ok(Variant {
                    ident: v.ident.clone(),
                    inner: u.unnamed.first().unwrap().ty.clone(),
                }),
                _ => Err(syn::Error::new_spanned(
                    v,
                    "Entity derive requires enum variants with a single unnamed field",
                )),
            }
        })
        .collect::<syn::Result<_>>()
        .unwrap_or_else(|e| panic!("{e}"));

    let variant_idents: Vec<&syn::Ident> = variants.iter().map(|v| &v.ident).collect();

    // `TryFrom<Enum>` for each inner type (the downcast used when attaching children).
    let try_from_impls = variants.iter().map(|v| {
        let vident = &v.ident;
        let inner = &v.inner;
        quote! {
            impl ::std::convert::TryFrom<#name> for #inner {
                type Error = #name;
                fn try_from(value: #name) -> ::std::result::Result<#inner, #name> {
                    match value {
                        #name::#vident(__x) => ::std::result::Result::Ok(__x),
                        __other => ::std::result::Result::Err(__other),
                    }
                }
            }
        }
    });

    // Dispatch arm per variant: match the record's discriminator against the inner type's
    // `__ENTITY_TYPE` const, then reconstruct via `__unmarshal`.
    let arms = variants.iter().map(|v| {
        let vident = &v.ident;
        let inner = &v.inner;
        quote! {
            __t if __t == #inner::__ENTITY_TYPE =>
                #name::#vident(#inner::__unmarshal::<#name>(record, index))
        }
    });

    quote! {
        impl ::rsync_safe_db::IsEntity for #name {
            fn id(&self) -> ::rsync_safe_db::uuid::Uuid {
                match self {
                    #( #name::#variant_idents(__inner) => __inner.id() ),*
                }
            }

            fn entity_type(&self) -> &'static str {
                match self {
                    #( #name::#variant_idents(__inner) => __inner.entity_type() ),*
                }
            }

            fn marshal_properties(&self)
                -> ::rsync_safe_db::serde_json::Map<String, ::rsync_safe_db::serde_json::Value>
            {
                match self {
                    #( #name::#variant_idents(__inner) => __inner.marshal_properties() ),*
                }
            }

            fn attributes(&self)
                -> ::std::collections::BTreeMap<&'static str, &dyn ::rsync_safe_db::IsEntity>
            {
                match self {
                    #( #name::#variant_idents(__inner) => __inner.attributes() ),*
                }
            }
        }

        impl ::rsync_safe_db::Unmarshal for #name {
            fn unmarshal(
                record: &::rsync_safe_db::Record,
                index: &::std::collections::HashMap<::rsync_safe_db::uuid::Uuid, #name>,
            ) -> #name {
                match record.entity_type.as_str() {
                    #( #arms, )*
                    __other => panic!("unknown entity type: {__other}"),
                }
            }
        }

        #(#try_from_impls)*
    }
}
