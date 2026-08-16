//! Derive macro support for `rsync_safe_db`.
//!
//! See the [`IsEntity`](rsync_safe_db::IsEntity) trait for details.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, LitStr, Type};

/// Derives [`rsync_safe_db::IsEntity`] (and the deserialization machinery) for a struct or enum.
///
/// # Structs
///
/// On a struct, the derive walks the named fields and routes each one based on a helper
/// attribute:
///
/// - `#[id]` (or a field literally named `id`): the entity's identifier.
/// - `#[property]`: serialized data. The field must be `serde::Serialize` (for marshaling) and
///   `serde::Deserialize` (for unmarshaling). A `Vec<T>` here is embedded inline as one property
///   value (serde handles it).
/// - `#[attribute]`: a child entity.
///   - For a single entity (`field: T` where `T: IsEntity`): the child is embedded and serialized
///     before the parent (existing behavior).
///   - For a `field: Vec<T>` where `T: IsEntity`: a *reference-list* attribute. The members are
///     serialized by reference: each becomes its own record linked back to a per-attribute
///     collection node via a `PartOf` relationship. On deserialize the field is reconstructed as
///     `Vec<T>`, sorted by id.
/// - `#[relationship(parent)]` / `#[relationship(supercedes)]`: a declared relationship to another
///   entity. The field type must be `Uuid` (the target id). `part_of` is structural (managed by
///   reference-list attributes) and may not be declared here.
/// - Unmarked fields are ignored by serialization, but note that `Self` is constructed field by
///   field during deserialization, so every field must be covered (id/property/attribute/relationship).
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
#[proc_macro_derive(Entity, attributes(id, property, attribute, relationship, entity))]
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

/// A declared relationship field's kind. `PartOf` is structural and not declarable.
#[derive(Copy, Clone)]
enum RelKind {
    Parent,
    Supercedes,
}

impl RelKind {
    /// The matching `Relationship` variant ident.
    fn variant(self) -> syn::Ident {
        match self {
            RelKind::Parent => syn::Ident::new("Parent", proc_macro2::Span::call_site()),
            RelKind::Supercedes => {
                syn::Ident::new("Supercedes", proc_macro2::Span::call_site())
            }
        }
    }
}

/// Classified fields of a struct.
struct Fields<'a> {
    id: &'a syn::Field,
    properties: Vec<&'a syn::Field>,
    single_attrs: Vec<&'a syn::Field>,
    list_attrs: Vec<&'a syn::Field>,
    relationships: Vec<(&'a syn::Field, RelKind)>,
}

/// Classifies a struct's fields into id / properties / single attributes / list attributes /
/// relationships.
fn classify_fields<'a>(
    fields: &'a syn::punctuated::Punctuated<syn::Field, syn::token::Comma>,
) -> syn::Result<Fields<'a>> {
    let mut id_field = None;
    let mut properties = Vec::new();
    let mut single_attrs = Vec::new();
    let mut list_attrs = Vec::new();
    let mut relationships = Vec::new();

    for f in fields {
        let is_id = f.attrs.iter().any(|a| a.path().is_ident("id"))
            || f.ident.as_ref().map(|i| *i == "id").unwrap_or(false);
        let is_property = f.attrs.iter().any(|a| a.path().is_ident("property"));
        let is_attribute = f.attrs.iter().any(|a| a.path().is_ident("attribute"));

        if is_id {
            id_field = Some(f);
        } else if is_attribute {
            if vec_inner(&f.ty).is_some() {
                list_attrs.push(f);
            } else {
                single_attrs.push(f);
            }
        } else if is_property {
            properties.push(f);
        } else if let Some(kind) = relationship_kind(f)? {
            relationships.push((f, kind));
        }
    }

    let id = id_field.ok_or_else(|| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            "Entity derive requires an `id` field (or a field marked #[id])",
        )
    })?;

    Ok(Fields {
        id,
        properties,
        single_attrs,
        list_attrs,
        relationships,
    })
}

/// Reads a `#[relationship(<kind>)]` attribute from a field. Returns `None` if absent.
fn relationship_kind(f: &syn::Field) -> syn::Result<Option<RelKind>> {
    for a in &f.attrs {
        if a.path().is_ident("relationship") {
            let ml = match &a.meta {
                syn::Meta::List(ml) => ml,
                _ => {
                    return Err(syn::Error::new_spanned(
                        &a.meta,
                        "expected #[relationship(<kind>)]",
                    ))
                }
            };
            let ident: syn::Ident = syn::parse2(ml.tokens.clone())?;
            let kind = match ident.to_string().as_str() {
                "parent" => RelKind::Parent,
                "supercedes" => RelKind::Supercedes,
                "part_of" => {
                    return Err(syn::Error::new_spanned(
                        ident,
                        "`part_of` is structural (managed by Vec<#[attribute]>); \
                         it cannot be declared with #[relationship]",
                    ))
                }
                other => {
                    return Err(syn::Error::new_spanned(
                        ident,
                        format!("unknown #[relationship] kind `{other}`; expected parent/supercedes"),
                    ))
                }
            };
            return Ok(Some(kind));
        }
    }
    Ok(None)
}

/// If `ty` is `Vec<Inner>`, returns `Some(&Inner)`.
fn vec_inner(ty: &Type) -> Option<&Type> {
    if let Type::Path(tp) = ty {
        if let Some(seg) = tp.path.segments.last() {
            if seg.ident == "Vec" {
                if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
                    if let Some(syn::GenericArgument::Type(t)) = args.args.first() {
                        return Some(t);
                    }
                }
            }
        }
    }
    None
}

fn expand_struct(
    name: &syn::Ident,
    s: &syn::DataStruct,
    entity_type: &LitStr,
) -> proc_macro2::TokenStream {
    let fields = match &s.fields {
        syn::Fields::Named(named) => &named.named,
        _ => panic!("Entity derive only supports structs with named fields"),
    };

    let classified = match classify_fields(fields) {
        Ok(c) => c,
        Err(e) => return e.to_compile_error(),
    };

    let id_field = classified.id;
    let id_ident = id_field.ident.clone().unwrap();

    // --- marshal side (Entity impl): properties ---
    let prop_inserts = classified.properties.iter().map(|f| {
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

    // --- marshal side: single attributes ---
    let attr_inserts = classified.single_attrs.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let key = ident.to_string();
        quote! {
            __map.insert(#key, &self.#ident as &dyn ::rsync_safe_db::IsEntity);
        }
    });

    // --- marshal side: list attributes ---
    let list_entries = classified.list_attrs.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let key = ident.to_string();
        quote! {
            __v.push(::rsync_safe_db::ListAttribute {
                name: #key,
                members: self.#ident
                    .iter()
                    .map(|__m| __m as &dyn ::rsync_safe_db::IsEntity)
                    .collect(),
            });
        }
    });

    // --- marshal side: relationships ---
    let rel_pushes = classified.relationships.iter().map(|(f, kind)| {
        let ident = f.ident.clone().unwrap();
        let variant = kind.variant();
        quote! {
            __v.push(::rsync_safe_db::Relationship::#variant(self.#ident));
        }
    });

    // --- unmarshal side (constructor) ---
    // `R` is the registry/sum type (e.g. `All`). Children are stored in the index as `R` and
    // downcast to the field type via `TryInto`, so this constructor is generic over `R` and does
    // not need to name the enum directly.
    let mut bounds: Vec<proc_macro2::TokenStream> = Vec::new();
    if !classified.single_attrs.is_empty() || !classified.list_attrs.is_empty() {
        bounds.push(quote!(R: ::std::clone::Clone));
        for f in &classified.single_attrs {
            let ty = &f.ty;
            bounds.push(quote!(R: ::std::convert::TryInto<#ty>));
        }
        for f in &classified.list_attrs {
            let inner = vec_inner(&f.ty).expect("list attribute must be Vec<T>");
            bounds.push(quote!(R: ::std::convert::TryInto<#inner>));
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

    let prop_binds = classified.properties.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let ty = &f.ty;
        let key = ident.to_string();
        quote! {
            let #ident: #ty = record.properties.get(#key)
                .and_then(|v| ::rsync_safe_db::serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
        }
    });

    let single_attr_binds = classified.single_attrs.iter().map(|f| {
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

    let list_attr_binds = classified.list_attrs.iter().map(|f| {
        let ident = f.ident.clone().unwrap();
        let inner = vec_inner(&f.ty).expect("list attribute must be Vec<T>");
        let key = ident.to_string();
        quote! {
            let #ident: ::std::vec::Vec<#inner> = {
                let __cn = *record.attributes.get(#key)
                    .expect(concat!("entity `", #entity_type, "`: missing list attribute `", #key, "`"));
                let __ids = partof.get(&__cn).cloned().unwrap_or_default();
                __ids.iter().map(|__mid| {
                    let __child = index.get(__mid)
                        .expect(concat!("entity `", #entity_type, "`: list attribute `", #key, "` member not in index"))
                        .clone();
                    match ::std::convert::TryInto::try_into(__child) {
                        ::std::result::Result::Ok(__v) => __v,
                        ::std::result::Result::Err(_) =>
                            panic!(concat!("entity `", #entity_type, "`: list attribute `", #key, "` member wrong type")),
                    }
                }).collect()
            };
        }
    });

    let rel_binds = classified.relationships.iter().map(|(f, kind)| {
        let ident = f.ident.clone().unwrap();
        let variant = kind.variant();
        quote! {
            let #ident: ::rsync_safe_db::uuid::Uuid = record.relationships.iter()
                .find_map(|__r| match __r {
                    ::rsync_safe_db::Relationship::#variant(__t) => Some(*__t),
                    _ => None,
                })
                .unwrap_or_default();
        }
    });

    let mut field_idents: Vec<proc_macro2::Ident> = vec![id_ident.clone()];
    for f in &classified.properties {
        field_idents.push(f.ident.clone().unwrap());
    }
    for f in &classified.single_attrs {
        field_idents.push(f.ident.clone().unwrap());
    }
    for f in &classified.list_attrs {
        field_idents.push(f.ident.clone().unwrap());
    }
    for (f, _) in &classified.relationships {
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

            fn list_attributes(&self)
                -> ::std::vec::Vec<::rsync_safe_db::ListAttribute<'_>>
            {
                let mut __v = ::std::vec::Vec::new();
                #(#list_entries)*
                __v
            }

            fn relationships(&self)
                -> ::std::vec::Vec<::rsync_safe_db::Relationship>
            {
                let mut __v = ::std::vec::Vec::new();
                #(#rel_pushes)*
                __v
            }
        }

        impl #name {
            /// The entity type discriminator, as a const (used by enum dispatch).
            pub const __ENTITY_TYPE: &'static str = #entity_type;

            /// Reconstruct this entity from a parsed record, resolving single child attributes from
            /// `index` (already-built registry values, keyed by id) and reference-list members from
            /// `partof` (collection-node id -> sorted member ids).
            pub fn __unmarshal<R>(
                record: &::rsync_safe_db::Record,
                index: &::std::collections::HashMap<::rsync_safe_db::uuid::Uuid, R>,
                partof: &::std::collections::HashMap<
                    ::rsync_safe_db::uuid::Uuid,
                    ::std::vec::Vec<::rsync_safe_db::uuid::Uuid>,
                >,
            ) -> Self
            #where_clause
            {
                #id_bind
                #(#prop_binds)*
                #(#single_attr_binds)*
                #(#list_attr_binds)*
                #(#rel_binds)*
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
                syn::Fields::Unnamed(u) if u.unnamed.len() == 1 => Ok(Variant {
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
                #name::#vident(#inner::__unmarshal::<#name>(record, index, partof))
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

            fn list_attributes(&self)
                -> ::std::vec::Vec<::rsync_safe_db::ListAttribute<'_>>
            {
                match self {
                    #( #name::#variant_idents(__inner) => __inner.list_attributes() ),*
                }
            }

            fn relationships(&self)
                -> ::std::vec::Vec<::rsync_safe_db::Relationship>
            {
                match self {
                    #( #name::#variant_idents(__inner) => __inner.relationships() ),*
                }
            }
        }

        impl ::rsync_safe_db::Unmarshal for #name {
            fn unmarshal(
                record: &::rsync_safe_db::Record,
                index: &::std::collections::HashMap<::rsync_safe_db::uuid::Uuid, #name>,
                partof: &::std::collections::HashMap<
                    ::rsync_safe_db::uuid::Uuid,
                    ::std::vec::Vec<::rsync_safe_db::uuid::Uuid>,
                >,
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
