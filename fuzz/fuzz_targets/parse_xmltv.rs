//! Specification 005: the XMLTV reader must never panic, whatever the guide holds.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tolocha_core::guide::xmltv::{XmltvSink, parse_xmltv};
use tolocha_core::guide::{GuideChannel, GuideError, Programme};

struct Ignore;

impl XmltvSink for Ignore {
    fn channel(&mut self, _: GuideChannel) {}
    fn programme(&mut self, _: &str, _: Programme) -> Result<(), GuideError> {
        Ok(())
    }
}

fuzz_target!(|data: &[u8]| {
    let mut input = data;
    let _ = parse_xmltv(&mut input, "es", 1 << 20, &mut Ignore);
});
