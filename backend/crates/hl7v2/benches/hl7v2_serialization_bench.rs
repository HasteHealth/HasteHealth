use criterion::{Criterion, criterion_group, criterion_main};
use haste_hl7v2::{parser::ParsedHL7V2Message, serialize::SerializeMessage};
use std::fmt::Write;

fn hl7_single_message_parse(c: &mut Criterion) {
    let hl7v2_message = include_str!("../test_data/message1.bin");

    c.bench_function("simple message", |b| {
        b.iter(|| {
            ParsedHL7V2Message::try_from(hl7v2_message).expect("Failed to parse HL7v2 message");
        });
    });

    // The same message with 200 OBX segments that use every separator.
    let mut large_message = hl7v2_message.to_string();
    for i in 0..200 {
        write!(
            large_message,
            "\rOBX|{i}|NM|1234^Glucose&Fasting^LN||{i}.5|mg/dL|70-99|N|||F|||20240101120000~20240102|A^B&C^D"
        )
        .expect("Writing to a String does not fail");
    }
    c.bench_function("large message", |b| {
        b.iter(|| {
            ParsedHL7V2Message::try_from(large_message.as_str())
                .expect("Failed to parse HL7v2 message");
        });
    });

    c.bench_function("simple message round trip", |b| {
        b.iter(|| {
            let message =
                ParsedHL7V2Message::try_from(hl7v2_message).expect("Failed to parse HL7v2 message");
            let _ = String::from(SerializeMessage(&message.0));
        });
    });

    let parsed =
        ParsedHL7V2Message::try_from(hl7v2_message).expect("Failed to parse HL7v2 message");
    c.bench_function("simple message serialize", |b| {
        b.iter(|| String::from(SerializeMessage(&parsed.0)));
    });

    // The same message with 200 OBX segments that use every separator.
    let mut large_message_text = hl7v2_message.to_string();
    for i in 0..200 {
        write!(
            large_message_text,
            "\rOBX|{i}|NM|1234^Glucose&Fasting^LN||{i}.5|mg/dL|70-99|N|||F|||20240101120000~20240102|A^B&C^D"
        )
        .expect("Writing to a String does not fail");
    }
    let large_parsed = ParsedHL7V2Message::try_from(large_message_text.as_str())
        .expect("Failed to parse HL7v2 message");
    c.bench_function("large message serialize", |b| {
        b.iter(|| String::from(SerializeMessage(&large_parsed.0)));
    });
}

criterion_group!(benches, hl7_single_message_parse);
criterion_main!(benches);
