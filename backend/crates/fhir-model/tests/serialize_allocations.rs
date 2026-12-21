//! Writing a resource into a buffer that is already large enough allocates
//! nothing: a list of primitives and the `_field` keys of their ids and
//! extensions are written from the resource itself.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use haste_fhir_model::r4::generated::resources::Patient;

thread_local! {
    /// Allocations made by this thread, so tests on other threads are not counted.
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The allocations made while the Patient `json` parses to is written, and the JSON written.
fn written(json: &str) -> (u64, String) {
    let patient: Patient = serde_json::from_str(json).expect("a valid Patient");
    let mut out = Vec::with_capacity(json.len() * 2);
    let before = ALLOCATIONS.with(Cell::get);
    serde_json::to_writer(&mut out, &patient).expect("serializes");
    let allocations = ALLOCATIONS.with(Cell::get) - before;
    (allocations, String::from_utf8(out).expect("UTF-8"))
}

#[test]
fn a_list_of_primitives_is_written_without_allocating() {
    let json = r#"{"resourceType":"Patient","id":"a","meta":{"profile":["http://hl7.org/fhir/us/core/StructureDefinition/us-core-patient"]},"name":[{"family":"Chalmers","given":["Peter","James"],"prefix":["Mr"]}],"address":[{"line":["534 Erewhon St","Apt 2"],"city":"PleasantVille"}]}"#;

    assert_eq!(written(json), (0, json.to_owned()));
}

#[test]
fn ids_and_extensions_of_primitives_are_written_without_allocating() {
    let json = r#"{"resourceType":"Patient","name":[{"given":["Peter","James"],"_given":[null,{"id":"second"}]}],"address":[{"_line":[{"id":"only-an-id"}],"line":["534 Erewhon St"],"city":"PleasantVille","_city":{"id":"city-id"}}]}"#;
    // A list's `_field` is written before its `field`, whichever was read first.
    let expected = r#"{"resourceType":"Patient","name":[{"_given":[null,{"id":"second"}],"given":["Peter","James"]}],"address":[{"_line":[{"id":"only-an-id"}],"line":["534 Erewhon St"],"city":"PleasantVille","_city":{"id":"city-id"}}]}"#;

    assert_eq!(written(json), (0, expected.to_owned()));
}
