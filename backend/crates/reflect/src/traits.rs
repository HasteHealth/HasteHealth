use std::{any::Any, fmt::Debug};

pub trait MetaValue: Any + Debug + Send + Sync {
    /// The names of the fields a value of this type can hold: a list fixed
    /// when the type is compiled, so asking for it allocates nothing.
    fn fields(&self) -> &'static [&'static str];

    fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue>;
    fn get_field_mut<'a>(&'a mut self, field: &str) -> Option<&'a mut dyn MetaValue>;

    fn get_index(&self, index: usize) -> Option<&dyn MetaValue>;
    fn get_index_mut(&mut self, index: usize) -> Option<&mut dyn MetaValue>;

    fn flatten(&self) -> Vec<&dyn MetaValue>;

    /// Pushes what [`flatten`](Self::flatten) returns onto `out`, in the same
    /// order. A type overrides it to push without a `Vec` of its own, so a
    /// repeating field of N values is flattened into one `Vec` rather than
    /// N + 1.
    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.extend(self.flatten());
    }

    fn as_any(&self) -> &dyn Any;

    /// [`as_any`](Self::as_any) for a value that is to be changed: the value
    /// itself, behind whichever `Option`, `Box` or enum variant holds it.
    fn as_any_mut(&mut self) -> &mut dyn Any;

    /// Empties a value that can be without content: an `Option` becomes
    /// `None` and a `Vec` loses its elements. Answers `false`, changing
    /// nothing, for a value that is always present.
    fn clear(&mut self) -> bool {
        false
    }

    /// Drops the elements of a repeating value that `keep` answers `false`
    /// for, in order. Does nothing to a single value.
    fn retain(&mut self, _keep: &mut dyn FnMut(&mut dyn MetaValue) -> bool) {}

    fn fhir_type(&self) -> &'static str;

    fn is_many(&self) -> bool;
}
