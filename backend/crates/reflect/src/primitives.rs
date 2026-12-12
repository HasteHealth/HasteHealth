use crate::traits::MetaValue;
use std::any::Any;

/// 067  public static final String `FP_String` = <http://hl7.org/fhirpath/System.String>;
/// 068  public static final String `FP_Boolean` = <http://hl7.org/fhirpath/System.Boolean>;
/// 069  public static final String `FP_Integer` = <http://hl7.org/fhirpath/System.Integer>;
/// 070  public static final String `FP_Decimal` = <http://hl7.org/fhirpath/System.Decimal>;
/// 071  public static final String `FP_Quantity` = <http://hl7.org/fhirpath/System.Quantity>;
/// 072  public static final String `FP_DateTime` = <http://hl7.org/fhirpath/System.DateTime>;
/// 073  public static final String `FP_Time` = <http://hl7.org/fhirpath/System.Time>;
impl MetaValue for i64 {
    fn fields(&self) -> &'static [&'static str] {
        &[]
    }

    fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn fhir_type(&self) -> &'static str {
        "http://hl7.org/fhirpath/System.Integer"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }
    fn is_many(&self) -> bool {
        false
    }
}

impl MetaValue for u64 {
    fn fields(&self) -> &'static [&'static str] {
        &[]
    }

    fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn fhir_type(&self) -> &'static str {
        "http://hl7.org/fhirpath/System.Integer"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }
    fn is_many(&self) -> bool {
        false
    }
}

impl MetaValue for f64 {
    fn fields(&self) -> &'static [&'static str] {
        &[]
    }

    fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn fhir_type(&self) -> &'static str {
        "http://hl7.org/fhirpath/System.Decimal"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }
    fn is_many(&self) -> bool {
        false
    }
}

impl MetaValue for bool {
    fn fields(&self) -> &'static [&'static str] {
        &[]
    }

    fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn fhir_type(&self) -> &'static str {
        "http://hl7.org/fhirpath/System.Boolean"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }
    fn is_many(&self) -> bool {
        false
    }
}

impl MetaValue for String {
    fn fields(&self) -> &'static [&'static str] {
        &[]
    }

    fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn fhir_type(&self) -> &'static str {
        "http://hl7.org/fhirpath/System.String"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }
    fn is_many(&self) -> bool {
        false
    }
}

impl MetaValue for &'static str {
    fn fields(&self) -> &'static [&'static str] {
        &[]
    }

    fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn fhir_type(&self) -> &'static str {
        "http://hl7.org/fhirpath/System.String"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }

    fn is_many(&self) -> bool {
        false
    }
}

impl<T> MetaValue for Vec<T>
where
    T: MetaValue,
{
    fn fields(&self) -> &'static [&'static str] {
        if let Some(first) = self.first() {
            first.fields()
        } else {
            &[]
        }
    }

    fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
        None
    }

    fn get_index(&self, index: usize) -> Option<&dyn MetaValue> {
        if self.get(index).is_some() {
            let k: &dyn MetaValue = &self[index];
            Some(k)
        } else {
            None
        }
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, index: usize) -> Option<&mut dyn MetaValue> {
        if self.get(index).is_some() {
            let k: &mut dyn MetaValue = &mut self[index];
            Some(k)
        } else {
            None
        }
    }

    fn fhir_type(&self) -> &'static str {
        if let Some(first) = self.first() {
            first.fhir_type()
        } else {
            ""
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn clear(&mut self) -> bool {
        Vec::clear(self);
        true
    }

    fn retain(&mut self, keep: &mut dyn FnMut(&mut dyn MetaValue) -> bool) {
        self.retain_mut(|item| keep(item));
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        let mut out = Vec::with_capacity(self.len());
        self.flatten_into(&mut out);
        out
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        for item in self {
            item.flatten_into(out);
        }
    }

    fn is_many(&self) -> bool {
        true
    }
}

// Used for mutable access which requires setting optional fields.
impl<T> MetaValue for Option<T>
where
    T: MetaValue,
{
    fn fields(&self) -> &'static [&'static str] {
        match self {
            Some(value) => value.fields(),
            None => &[],
        }
    }

    fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue> {
        self.as_ref().and_then(|value| value.get_field(field))
    }

    fn fhir_type(&self) -> &'static str {
        match self {
            Some(value) => value.fhir_type(),
            None => "",
        }
    }

    fn as_any(&self) -> &dyn Any {
        match self {
            Some(value) => value.as_any(),
            None => self,
        }
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        match self {
            Some(value) => value.as_any_mut(),
            None => self,
        }
    }

    fn clear(&mut self) -> bool {
        *self = None;
        true
    }

    fn retain(&mut self, keep: &mut dyn FnMut(&mut dyn MetaValue) -> bool) {
        if let Some(value) = self {
            value.retain(keep);
        }
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        self.as_ref().map_or_else(Vec::new, |v| v.flatten())
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        if let Some(value) = self {
            value.flatten_into(out);
        }
    }

    fn get_index(&self, index: usize) -> Option<&dyn MetaValue> {
        self.as_ref().and_then(|v| v.get_index(index))
    }

    fn get_field_mut<'a>(&'a mut self, field: &str) -> Option<&'a mut dyn MetaValue> {
        self.as_mut().and_then(|value| value.get_field_mut(field))
    }

    fn get_index_mut(&mut self, index: usize) -> Option<&mut dyn MetaValue> {
        self.as_mut().and_then(|v| v.get_index_mut(index))
    }

    fn is_many(&self) -> bool {
        self.as_ref().is_some_and(super::traits::MetaValue::is_many)
    }
}

impl<T> MetaValue for Box<T>
where
    T: MetaValue,
{
    fn fields(&self) -> &'static [&'static str] {
        self.as_ref().fields()
    }

    fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue> {
        self.as_ref().get_field(field)
    }

    fn fhir_type(&self) -> &'static str {
        self.as_ref().fhir_type()
    }

    /// The inner value, like every other method here: a `Box` is how a
    /// singular field holds its value, not a value of its own, so a downcast
    /// to `T` finds it whether or not the field boxes it. `Option` does the
    /// same for `Some`.
    fn as_any(&self) -> &dyn Any {
        self.as_ref().as_any()
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self.as_mut().as_any_mut()
    }

    fn clear(&mut self) -> bool {
        self.as_mut().clear()
    }

    fn retain(&mut self, keep: &mut dyn FnMut(&mut dyn MetaValue) -> bool) {
        self.as_mut().retain(keep);
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        self.as_ref().flatten()
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        self.as_ref().flatten_into(out);
    }

    fn get_index(&self, index: usize) -> Option<&dyn MetaValue> {
        self.as_ref().get_index(index)
    }

    fn get_field_mut<'a>(&'a mut self, field: &str) -> Option<&'a mut dyn MetaValue> {
        self.as_mut().get_field_mut(field)
    }

    fn get_index_mut(&mut self, index: usize) -> Option<&mut dyn MetaValue> {
        self.as_mut().get_index_mut(index)
    }
    fn is_many(&self) -> bool {
        self.as_ref().is_many()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_value_is_reached_through_what_holds_it() {
        let mut held: Option<Box<String>> = Some(Box::new("a".to_string()));
        held.as_any_mut()
            .downcast_mut::<String>()
            .unwrap()
            .push('b');
        assert_eq!(held.as_deref().map(String::as_str), Some("ab"));

        // An empty option holds nothing to reach, and is itself what is given.
        let mut empty: Option<Box<String>> = None;
        assert!(empty.as_any_mut().is::<Option<Box<String>>>());
    }

    #[test]
    fn what_can_be_absent_is_cleared() {
        let mut optional: Option<Box<String>> = Some(Box::new("a".to_string()));
        assert!(MetaValue::clear(&mut optional));
        assert_eq!(optional, None);

        let mut repeating = vec![1_i64, 2];
        assert!(MetaValue::clear(&mut repeating));
        assert!(repeating.is_empty());

        // A value that is always present stays as it is, also behind a box.
        let mut required = Box::new(1_i64);
        assert!(!MetaValue::clear(&mut required));
        assert_eq!(*required, 1);
    }

    #[test]
    fn a_repeating_value_retains_what_is_kept() {
        let even = |value: &mut dyn MetaValue| {
            value
                .as_any()
                .downcast_ref::<i64>()
                .is_some_and(|v| v % 2 == 0)
        };
        let mut repeating: Option<Vec<i64>> = Some(vec![1, 2, 3, 4]);
        MetaValue::retain(&mut repeating, &mut { even });
        assert_eq!(repeating, Some(vec![2, 4]));

        // The elements can be changed as they are kept.
        MetaValue::retain(&mut repeating, &mut |value| {
            value.as_any_mut().downcast_mut::<i64>().is_some_and(|v| {
                *v *= 10;
                true
            })
        });
        assert_eq!(repeating, Some(vec![20, 40]));

        // A single value is no list to retain from.
        let mut single = 1_i64;
        MetaValue::retain(&mut single, &mut |_| false);
        assert_eq!(single, 1);
    }

    #[test]
    fn flattening_into_a_list_adds_what_flatten_returns() {
        let integers = |values: &[&dyn MetaValue]| -> Vec<i64> {
            values
                .iter()
                .filter_map(|value| value.as_any().downcast_ref::<i64>().copied())
                .collect()
        };
        let repeating: Option<Vec<Option<Box<i64>>>> =
            Some(vec![Some(Box::new(1)), None, Some(Box::new(3))]);
        assert_eq!(integers(&MetaValue::flatten(&repeating)), [1, 3]);

        // What the list already holds stays, ahead of what is added.
        let first = 0_i64;
        let mut out: Vec<&dyn MetaValue> = vec![&first];
        repeating.flatten_into(&mut out);
        assert_eq!(integers(&out), [0, 1, 3]);

        // A value that is absent adds nothing.
        let absent: Option<Vec<i64>> = None;
        absent.flatten_into(&mut out);
        assert_eq!(out.len(), 3);
    }
}
