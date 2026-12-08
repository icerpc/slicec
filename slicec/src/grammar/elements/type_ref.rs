// Copyright (c) ZeroC, Inc.

use super::super::*;
use crate::slice_file::Span;
use crate::utils::ptr_util::WeakPtr;

#[derive(Debug)]
pub struct TypeRef<T: Element + ?Sized = dyn Type> {
    pub definition: TypeRefDefinition<T>,
    pub underlying_alias: Option<WeakPtr<TypeAlias>>,
    pub is_optional: bool,
    pub scope: Scope,
    pub attributes: Vec<WeakPtr<Attribute>>,
    pub span: Span,
}

impl<T: Element + ?Sized> TypeRef<T> {
    pub fn definition(&self) -> &T {
        match &self.definition {
            TypeRefDefinition::Patched(ptr) => ptr.borrow(),
            _ => panic!("dereferenced unpatched type reference"),
        }
    }

    pub fn underlying_alias(&self) -> Option<&TypeAlias> {
        self.underlying_alias.as_ref().map(WeakPtr::borrow)
    }

    pub(crate) fn patch(&mut self, ptr: WeakPtr<T>, alias: Option<WeakPtr<TypeAlias>>) {
        // Assert that the typeref hasn't already been patched.
        debug_assert!(matches!(&self.definition, TypeRefDefinition::Unpatched(_)));
        self.definition = TypeRefDefinition::Patched(ptr);
        self.underlying_alias = alias;
    }

    pub(crate) fn downcast<U: Element + 'static>(&self) -> Result<TypeRef<U>, ()> {
        let definition = match &self.definition {
            TypeRefDefinition::Patched(ptr) => match ptr.clone().downcast::<U>() {
                Ok(new_ptr) => TypeRefDefinition::Patched(new_ptr),
                Err(_) => return Err(()),
            },
            TypeRefDefinition::Unpatched(identifier) => TypeRefDefinition::Unpatched(identifier.clone()),
        };

        Ok(TypeRef {
            definition,
            underlying_alias: self.underlying_alias.clone(),
            is_optional: self.is_optional,
            scope: self.scope.clone(),
            attributes: self.attributes.clone(),
            span: self.span.clone(),
        })
    }
}

impl<T: Type + ?Sized> TypeRef<T> {
    // This intentionally shadows the trait method of the same name on `Type`.
    pub fn type_string(&self) -> String {
        let mut s = match &self.definition {
            TypeRefDefinition::Patched(ptr) => ptr.borrow().type_string(),
            TypeRefDefinition::Unpatched(ident) => ident.value.clone(),
        };
        if self.is_optional {
            s += "?";
        }
        s
    }
}

impl<T: Element + ?Sized> std::ops::Deref for TypeRef<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.definition()
    }
}

impl Attributable for TypeRef<dyn Type> {
    fn attributes(&self) -> Vec<&Attribute> {
        let mut attributes_list: Vec<_> = self.attributes.iter().map(WeakPtr::borrow).collect();
        if let Some(alias) = self.underlying_alias() {
            attributes_list.extend(alias.underlying.attributes());
        }
        attributes_list
    }

    fn all_attributes(&self) -> Vec<&Attribute> {
        self.attributes()
    }
}

implement_Element_for!(TypeRef<T>, "type reference", Element + ?Sized);
implement_Symbol_for!(TypeRef<T>, Element + ?Sized);
implement_Scoped_Symbol_for!(TypeRef<T>, Element + ?Sized);

#[derive(Debug)]
pub enum TypeRefDefinition<T: Element + ?Sized> {
    Patched(WeakPtr<T>),
    Unpatched(Identifier),
}
